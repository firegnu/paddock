//! The main thread owns the audio engine. Its tap feeds one recognition request
//! at a time, or none during playback. Only the main thread can reopen the mic.
mod capture;
pub(crate) use capture::Microphone;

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
    state: State<Recording>,
    pub repositories: Vec<String>,
    phrase: Phrase,
}

#[derive(Default)]
enum State<T> {
    #[default]
    Start,
    Waiting(mpsc::Receiver<()>),
    Listening(T),
    Disabled,
}

impl Dictation {
    pub fn level(&self) -> u8 {
        match &self.state {
            State::Listening(recording) => recording.input.tap.level.load(Relaxed),
            _ => 0,
        }
    }
}

impl Input for Dictation {
    fn hearing(&self) -> bool {
        self.phrase.first.is_some()
    }

    fn poll(&mut self, now: Instant) -> Option<Heard> {
        match &mut self.state {
            State::Disabled => return None,
            State::Waiting(done) if done.try_recv().is_err() => return None,
            State::Listening(recording) => {
                // A change of input can also interrupt the task using the old format.
                let reopen = recording.input.reopen();
                let mut finished = reopen || recording.active.is_none();
                for update in recording
                    .active
                    .iter()
                    .flat_map(|task| task.results.try_iter())
                {
                    match update {
                        Update::Text(text, last) => {
                            self.phrase.update(text, now);
                            finished |= last;
                        }
                        Update::Restart => finished = true,
                        Update::Failed(_) if reopen => (),
                        Update::Failed(message) => {
                            self.state = State::Disabled;
                            return Some(Heard::Notice(message));
                        }
                    }
                }
                let heard = self.phrase.heard(now, finished);
                if reopen {
                    self.state = State::Start;
                } else if finished || matches!(heard, Some(Heard::Words(_))) {
                    recording.listen(&self.repositories);
                }
                return heard;
            }
            _ => {}
        }
        match start(true, || Recording::open(&self.repositories)) {
            Ok(state) => self.state = state,
            Err(message) => {
                self.state = State::Disabled;
                return Some(Heard::Notice(message));
            }
        }
        self.phrase.heard(now, false)
    }

    fn pause(&mut self, unexpected: bool) {
        self.phrase.pause(unexpected);
        if let State::Listening(recording) = &mut self.state {
            recording.suspend();
        }
    }

    fn close(&mut self) {
        self.phrase = Phrase::default();
        if matches!(self.state, State::Listening(_)) {
            self.state = State::Start;
        }
    }
}

fn start<T>(
    speech: bool,
    open: impl FnOnce() -> Result<T, &'static str>,
) -> Result<State<T>, &'static str> {
    // A command-line build lacks the usage strings. macOS can terminate it on access.
    let bundle = NSBundle::mainBundle();
    if bundle
        .objectForInfoDictionaryKey(ns_string!("NSMicrophoneUsageDescription"))
        .is_none()
        || speech
            && bundle
                .objectForInfoDictionaryKey(ns_string!("NSSpeechRecognitionUsageDescription"))
                .is_none()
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
        if !speech {
            return open().map(State::Listening);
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
    open().map(State::Listening)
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

fn input_device() -> Option<Retained<NSString>> {
    // SAFETY: called after authorization with the system audio media type.
    unsafe { Some(AVCaptureDevice::defaultDeviceWithMediaType(AVMediaTypeAudio?)?.uniqueID()) }
}

struct Recognition {
    task: Retained<SFSpeechRecognitionTask>,
    results: mpsc::Receiver<Update>,
}

struct TapRequest(Retained<SFSpeechAudioBufferRecognitionRequest>);

// SAFETY: only a fully configured live-audio request crosses into the tap.
// The audio thread can only append PCM buffers under the tap mutex. The main
// thread takes the request back under that mutex before endAudio and release.
// The recognizer, task and engine stay on the main thread.
unsafe impl Send for TapRequest {}

/// The tap never waits for the main thread. Removing a request waits for any
/// in-flight append, so endAudio cannot race the last buffer.
struct Tap<R> {
    request: Mutex<Option<R>>,
    level: AtomicU8,
}

impl<R> Tap<R> {
    fn new() -> Self {
        Self {
            request: Mutex::new(None),
            level: AtomicU8::new(0),
        }
    }

    fn replace(&self, request: Option<R>) -> Option<R> {
        let mut slot = self.request.lock().unwrap();
        self.level.store(0, Relaxed);
        std::mem::replace(&mut *slot, request)
    }

    fn append(&self, append: impl FnOnce(&R) -> u8) {
        if let Ok(slot) = self.request.try_lock()
            && let Some(request) = slot.as_ref()
        {
            self.level.store(append(request), Relaxed);
        }
    }
}

#[test]
fn the_same_tap_feeds_only_the_current_request_and_nothing_during_playback() {
    let tap = Tap::new();
    tap.replace(Some(1));
    tap.append(|request| {
        assert_eq!(*request, 1);
        7
    });
    assert_eq!(tap.level.load(Relaxed), 7);
    assert_eq!(tap.replace(Some(2)), Some(1));
    tap.append(|request| {
        assert_eq!(*request, 2);
        6
    });
    assert_eq!(tap.replace(None), Some(2));
    tap.append(|_| panic!("playback reached recognition"));
    assert_eq!(tap.level.load(Relaxed), 0);
    tap.replace(Some(3));
    tap.append(|request| {
        assert_eq!(*request, 3);
        4
    });
    assert_eq!(tap.level.load(Relaxed), 4);
}

struct Device<R> {
    engine: Retained<AVAudioEngine>,
    device: Option<Retained<NSString>>,
    tap: Arc<Tap<R>>,
}

impl<R: Send + 'static> Device<R> {
    fn open(append: fn(&R, &AVAudioPCMBuffer) -> u8) -> Result<Self, &'static str> {
        // SAFETY: only after microphone access, on the main thread. The tap borrows
        // its buffer for this call only and never waits for a request.
        unsafe {
            let device = input_device();
            let engine = AVAudioEngine::new();
            let input = engine.inputNode();
            let format = input.inputFormatForBus(0);
            if format.channelCount() == 0 || format.sampleRate() <= 0.0 {
                return Err(NO_INPUT);
            }
            let tap = Arc::new(Tap::<R>::new());
            let callback = {
                let tap = tap.clone();
                RcBlock::new(
                    move |buffer: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
                        tap.append(|request| append(request, buffer.as_ref()));
                    },
                )
            };
            // Bus zero of a fresh engine, using the device's own format (including Bluetooth).
            let frames = (format.sampleRate() / 10.0).ceil() as u32;
            input.installTapOnBus_bufferSize_format_block(
                0,
                frames,
                None,
                RcBlock::as_ptr(&callback),
            );
            Ok(Self {
                engine,
                device,
                tap,
            })
        }
    }

    fn start(&self) -> Result<(), &'static str> {
        // SAFETY: one start per fresh engine, with a tap already installed.
        unsafe { self.engine.startAndReturnError().map_err(|_| NO_INPUT) }
    }

    fn reopen(&self) -> bool {
        // SAFETY: only the owner queries the running engine.
        !unsafe { self.engine.isRunning() } || self.device != input_device()
    }
}

fn recognizer() -> Result<Retained<SFSpeechRecognizer>, &'static str> {
    let locale = NSLocale::localeWithLocaleIdentifier(ns_string!("zh-CN"));
    // SAFETY: created only after both grants, on the main thread. Reject a fallback
    // locale or a network-only recognizer before opening the input device.
    unsafe {
        let recognizer = SFSpeechRecognizer::initWithLocale(SFSpeechRecognizer::alloc(), &locale)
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
        Ok(recognizer)
    }
}

fn recognize(
    recognizer: &SFSpeechRecognizer,
    repositories: &[String],
    partial: bool,
) -> (TapRequest, Recognition) {
    // SAFETY: this recognizer and each new request belong to this recording.
    // Each task has a private channel. Retired tasks cannot supply new text.
    unsafe {
        let request = SFSpeechAudioBufferRecognitionRequest::new();
        request.setRequiresOnDeviceRecognition(true);
        request.setShouldReportPartialResults(partial);
        request.setAddsPunctuation(true);
        let hints: Vec<_> = repositories
            .iter()
            .map(|name| NSString::from_str(name))
            .collect();
        request.setContextualStrings(&NSArray::from_retained_slice(&hints));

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
        (TapRequest(request), Recognition { task, results })
    }
}

struct Recording {
    input: Device<TapRequest>,
    recognizer: Retained<SFSpeechRecognizer>,
    active: Option<Recognition>,
}

impl Recording {
    fn open(repositories: &[String]) -> Result<Self, &'static str> {
        let recognizer = recognizer()?;
        let input = Device::open(|TapRequest(request), buffer| {
            // SAFETY: only this tap appends to the installed live request.
            unsafe { request.appendAudioPCMBuffer(buffer) };
            input_level(buffer)
        })?;
        let mut recording = Self {
            input,
            recognizer,
            active: None,
        };
        recording.listen(repositories);
        recording.input.start()?;
        Ok(recording)
    }

    fn listen(&mut self, repositories: &[String]) {
        self.suspend();
        let (request, task) = recognize(&self.recognizer, repositories, true);
        self.active = Some(task);
        self.input.tap.replace(Some(request));
    }

    fn suspend(&mut self) {
        if let Some(active) = self.active.take() {
            let TapRequest(request) = self.input.tap.replace(None).unwrap();
            // SAFETY: the tap no longer holds the request and no append is in flight.
            unsafe {
                request.endAudio();
                active.task.cancel();
            }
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
        self.suspend();
    }
}

impl<R> Drop for Device<R> {
    fn drop(&mut self) {
        // SAFETY: this instance installed exactly one tap, even on start failure.
        unsafe {
            self.engine.stop();
            self.engine.inputNode().removeTapOnBus(0);
        }
    }
}
