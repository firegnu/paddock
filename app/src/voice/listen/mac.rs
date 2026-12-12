//! The main thread owns the engine and task. Callbacks can only supply data to this
//! particular request, never open a microphone or restart a cancelled session.
use super::{Heard, Input, Phrase};
use block2::RcBlock;
use objc2::{AnyThread, rc::Retained, runtime::Bool};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_avf_audio::{AVAudioEngine, AVAudioPCMBuffer, AVAudioTime};
use objc2_foundation::{NSArray, NSBundle, NSError, NSLocale, NSString, ns_string};
use objc2_speech::{
    SFSpeechAudioBufferRecognitionRequest, SFSpeechRecognitionResult, SFSpeechRecognitionTask,
    SFSpeechRecognizer, SFSpeechRecognizerAuthorizationStatus as SpeechAccess,
};
use std::{
    ptr::NonNull,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering::Relaxed},
        mpsc,
    },
    time::Instant,
};

const ENABLE_DICTATION: &str = "请在系统设置的键盘里打开听写";
const NO_CHINESE: &str = "系统找不到普通话识别器，请检查听写语言。";
const NO_INPUT: &str = "无法打开麦克风，请检查系统声音输入，再重新打开语音。";

#[derive(Default)]
pub(crate) struct Dictation {
    state: State,
    pub repositories: Vec<String>,
    phrase: Phrase,
}

#[derive(Default)]
enum State {
    #[default]
    Start,
    Waiting(mpsc::Receiver<()>),
    Listening(Recording),
    Disabled,
}

impl Dictation {
    pub fn level(&self) -> u8 {
        match &self.state {
            State::Listening(recording) => recording.level.load(Relaxed),
            _ => 0,
        }
    }
}

impl Input for Dictation {
    fn poll(&mut self) -> Option<Heard> {
        match &mut self.state {
            State::Disabled => return None,
            State::Waiting(done) if done.try_recv().is_err() => return None,
            State::Listening(recording) => {
                let mut finished = false;
                let now = Instant::now();
                for update in recording.results.try_iter() {
                    match update {
                        Update::Text(text, last) => {
                            self.phrase.update(text, now);
                            finished |= last;
                        }
                        Update::Restart => finished = true,
                        Update::Failed(message) => {
                            self.state = State::Disabled;
                            return Some(Heard::Notice(message));
                        }
                    }
                }
                // A change of input device can stop the engine. Reopen with the new format.
                // SAFETY: only the owner queries the running engine.
                finished |= !unsafe { recording.engine.isRunning() };
                let text = self.phrase.take(now, finished);
                if finished || text.is_some() {
                    self.state = State::Start;
                }
                return text.map(Heard::Words);
            }
            _ => {}
        }
        match start(&self.repositories) {
            Ok(state) => self.state = state,
            Err(message) => {
                self.state = State::Disabled;
                return Some(Heard::Notice(message));
            }
        }
        None
    }

    fn pause(&mut self) {
        self.phrase = Phrase::default();
        if matches!(self.state, State::Listening(_)) {
            self.state = State::Start;
        }
    }
}

fn start(repositories: &[String]) -> Result<State, &'static str> {
    // A command-line build lacks the usage strings. macOS can terminate it on access.
    let bundle = NSBundle::mainBundle();
    if [
        ns_string!("NSMicrophoneUsageDescription"),
        ns_string!("NSSpeechRecognitionUsageDescription"),
    ]
    .iter()
    .any(|key| bundle.objectForInfoDictionaryKey(key).is_none())
    {
        return Ok(State::Disabled);
    }

    // SAFETY: request one permission at a time. The copied blocks only wake this instance;
    // the next poll checks both statuses again before doing anything with the device.
    unsafe {
        let audio = AVMediaTypeAudio.ok_or(NO_INPUT)?;
        match AVCaptureDevice::authorizationStatusForMediaType(audio) {
            AVAuthorizationStatus::NotDetermined => {
                let (send, done) = mpsc::channel();
                let callback = RcBlock::new(move |_: Bool| {
                    let _ = send.send(());
                });
                AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &callback);
                return Ok(State::Waiting(done));
            }
            AVAuthorizationStatus::Authorized => {}
            _ => return Err("请在系统设置的隐私与安全性里允许 paddock 使用麦克风。"),
        }
        match SFSpeechRecognizer::authorizationStatus() {
            SpeechAccess::NotDetermined => {
                let (send, done) = mpsc::channel();
                let callback = RcBlock::new(move |_: SpeechAccess| {
                    let _ = send.send(());
                });
                SFSpeechRecognizer::requestAuthorization(&callback);
                return Ok(State::Waiting(done));
            }
            SpeechAccess::Authorized => {}
            _ => return Err("请在系统设置的隐私与安全性里允许 paddock 使用语音识别。"),
        }
    }
    Recording::open(repositories).map(State::Listening)
}

enum Update {
    Text(String, bool),
    Restart,
    Failed(&'static str),
}

impl Update {
    fn error(domain: &str, code: isize) -> Self {
        match (domain, code) {
            ("kLSRErrorDomain", 201) => Self::Failed(ENABLE_DICTATION),
            ("kLSRErrorDomain", 102) => {
                Self::Failed("缺少普通话语音数据，请在听写里添加普通话，等下载完成后再试。")
            }
            // No speech, a previous task still ending, an interruption or
            // a recognition timeout shouldn't require toggling Voice.
            ("kAFAssistantErrorDomain", 1100 | 1101 | 1107 | 1110)
            | ("SFSpeechErrorDomain", 12) => Self::Restart,
            _ => Self::Failed("本机语音识别中断了，请重新打开语音。"),
        }
    }
}

#[test]
fn disabled_dictation_and_missing_speech_data_have_different_remedies() {
    assert!(matches!(
        Update::error("kLSRErrorDomain", 201),
        Update::Failed("请在系统设置的键盘里打开听写")
    ));
    assert!(
        matches!(Update::error("kLSRErrorDomain", 102), Update::Failed(message) if message.contains("下载"))
    );
}

struct Recording {
    engine: Retained<AVAudioEngine>,
    _recognizer: Retained<SFSpeechRecognizer>,
    request: Retained<SFSpeechAudioBufferRecognitionRequest>,
    task: Retained<SFSpeechRecognitionTask>,
    accepting: Arc<Mutex<bool>>,
    level: Arc<AtomicU8>,
    results: mpsc::Receiver<Update>,
}

impl Recording {
    fn open(repositories: &[String]) -> Result<Self, &'static str> {
        let locale = NSLocale::localeWithLocaleIdentifier(ns_string!("zh-CN"));
        // SAFETY: created only after both grants, on the main thread. Reject a fallback
        // locale or a network-only recognizer before opening the input device.
        unsafe {
            let recognizer =
                SFSpeechRecognizer::initWithLocale(SFSpeechRecognizer::alloc(), &locale)
                    .ok_or(NO_CHINESE)?;
            if !recognizer.isAvailable() {
                return Err(ENABLE_DICTATION);
            }
            if recognizer.locale().languageCode().to_string() != "zh" {
                return Err(NO_CHINESE);
            }
            if !recognizer.supportsOnDeviceRecognition() {
                return Err("这台 Mac 暂时不支持在本机识别普通话，已停止听写。");
            }
            let request = SFSpeechAudioBufferRecognitionRequest::new();
            request.setRequiresOnDeviceRecognition(true);
            request.setShouldReportPartialResults(true);
            request.setAddsPunctuation(true);
            let hints: Vec<_> = repositories
                .iter()
                .map(|name| NSString::from_str(name))
                .collect();
            request.setContextualStrings(&NSArray::from_retained_slice(&hints));

            let engine = AVAudioEngine::new();
            let input = engine.inputNode();
            let format = input.inputFormatForBus(0);
            if format.channelCount() == 0 || format.sampleRate() <= 0.0 {
                return Err(NO_INPUT);
            }

            let (send, results) = mpsc::channel();
            let callback = RcBlock::new(
                move |result: *mut SFSpeechRecognitionResult, error: *mut NSError| {
                    // Both nullable arguments are borrowed only for the duration of this call.
                    if let Some(result) = result.as_ref() {
                        let text = result.bestTranscription().formattedString().to_string();
                        let _ = send.send(Update::Text(text, result.isFinal()));
                    }
                    if let Some(error) = error.as_ref() {
                        let update = Update::error(&error.domain().to_string(), error.code());
                        let _ = send.send(update);
                    }
                },
            );
            let task = recognizer.recognitionTaskWithRequest_resultHandler(&request, &callback);
            let accepting = Arc::new(Mutex::new(true));
            let level = Arc::new(AtomicU8::new(0));
            let tap = {
                let level = level.clone();
                let request = request.clone();
                let accepting = accepting.clone();
                RcBlock::new(
                    move |buffer: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
                        // The tap owns its request and never waits for the main thread. Keep the
                        // gate through append so endAudio cannot race the last buffer.
                        if let Ok(open) = accepting.try_lock()
                            && *open
                        {
                            level.store(input_level(buffer.as_ref()), Relaxed);
                            request.appendAudioPCMBuffer(buffer.as_ref());
                        }
                    },
                )
            };
            // Bus zero of a fresh engine, using the device's own format (including Bluetooth).
            let frames = (format.sampleRate() / 10.0).ceil() as u32;
            input.installTapOnBus_bufferSize_format_block(0, frames, None, RcBlock::as_ptr(&tap));
            let recording = Self {
                engine,
                _recognizer: recognizer,
                request,
                task,
                accepting,
                level,
                results,
            };
            recording
                .engine
                .startAndReturnError()
                .map_err(|_| NO_INPUT)?;
            Ok(recording)
        }
    }
}

/// A small number of steps for the ear's halo. No audio leaves the tap for drawing.
fn input_level(buffer: &AVAudioPCMBuffer) -> u8 {
    // SAFETY: inside the tap. The first channel has frameLength samples at stride
    // intervals, whether or not the input device interleaves its channels.
    unsafe {
        let frames = buffer.frameLength() as usize;
        let Some(channel) = buffer.floatChannelData().as_ref() else {
            return 0;
        };
        if frames == 0 {
            return 0;
        }
        let stride = buffer.stride();
        let energy: f32 = (0..frames)
            .map(|i| (*channel.as_ptr().add(i * stride)).powi(2))
            .sum();
        ((energy / frames as f32).sqrt() * 100.).min(10.) as u8
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        *self.accepting.lock().unwrap() = false;
        // SAFETY: this instance installed exactly one tap. Stop input before ending the
        // request, including on start failure. Late results have no reader in the next session.
        unsafe {
            self.engine.stop();
            self.engine.inputNode().removeTapOnBus(0);
            self.request.endAudio();
            self.task.cancel();
        }
    }
}
