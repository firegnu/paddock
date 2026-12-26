//! Convert device buffers in the tap. No recognizer or Speech grant is needed
//! until Apple actually has to transcribe a buffer.
use super::*;
use crate::voice::listen::local::{Chunk, REPEAT, Source};
use objc2_avf_audio::{
    AVAudioBuffer, AVAudioCommonFormat, AVAudioConverter, AVAudioConverterInputStatus as Status,
    AVAudioConverterOutputStatus, AVAudioFormat,
};
use std::{cell::Cell, sync::atomic::AtomicBool};

fn mono() -> Option<Retained<AVAudioFormat>> {
    // SAFETY: 16 kHz mono, native little-endian signed samples.
    unsafe {
        AVAudioFormat::initWithCommonFormat_sampleRate_channels_interleaved(
            AVAudioFormat::alloc(),
            AVAudioCommonFormat::PCMFormatInt16,
            16000.,
            1,
            false,
        )
    }
}

fn convert(converter: &AVAudioConverter, buffer: &AVAudioPCMBuffer) -> Option<Vec<u8>> {
    // SAFETY: the converter belongs to one tap. Its synchronous input block borrows
    // this buffer just once. NoDataNow keeps resampler history for the next callback.
    unsafe {
        let frames = f64::from(buffer.frameLength()) * 16000. / buffer.format().sampleRate();
        let output = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
            AVAudioPCMBuffer::alloc(),
            &converter.outputFormat(),
            frames.ceil() as u32,
        )?;
        let input = Cell::new(
            std::ptr::from_ref(buffer)
                .cast_mut()
                .cast::<AVAudioBuffer>(),
        );
        let block = RcBlock::new(move |_: u32, mut status: NonNull<Status>| {
            let data = input.replace(std::ptr::null_mut());
            *status.as_mut() = if data.is_null() {
                Status::NoDataNow
            } else {
                Status::HaveData
            };
            data
        });
        let result = converter.convertToBuffer_error_withInputFromBlock(
            &output,
            None,
            RcBlock::as_ptr(&block),
        );
        if result == AVAudioConverterOutputStatus::Error {
            return None;
        }
        let samples = output.int16ChannelData().as_ref()?.as_ptr();
        Some(
            std::slice::from_raw_parts(samples.cast::<u8>(), output.frameLength() as usize * 2)
                .to_vec(),
        )
    }
}

struct Feed {
    converter: Retained<AVAudioConverter>,
    send: mpsc::SyncSender<Chunk>,
    failed: Arc<AtomicBool>,
}

impl Feed {
    fn append(&self, buffer: &AVAudioPCMBuffer) -> u8 {
        let end = Instant::now();
        // SAFETY: measure the original tap frames, not variable resampler output.
        let duration = unsafe { f64::from(buffer.frameLength()) / buffer.format().sampleRate() };
        let start = end - std::time::Duration::from_secs_f64(duration);
        let level = input_level(buffer);
        if let Some(pcm) = convert(&self.converter, buffer)
            && self
                .send
                .try_send(Chunk {
                    start,
                    end,
                    voiced: level > 0,
                    pcm,
                })
                .is_ok()
        {
            return level;
        }
        // Never send a fragment after a conversion error or an overrun.
        self.failed.store(true, Relaxed);
        0
    }
}

struct Capture {
    device: Device<Feed>,
    chunks: Option<mpsc::Receiver<Chunk>>,
    failed: Arc<AtomicBool>,
}

impl Capture {
    fn open() -> Result<Self, &'static str> {
        let device = Device::open(Feed::append)?;
        let mut capture = Self {
            device,
            chunks: None,
            failed: Arc::default(),
        };
        capture.resume()?;
        capture.device.start()?;
        Ok(capture)
    }

    fn resume(&mut self) -> Result<(), &'static str> {
        if self.chunks.is_some() {
            return Ok(());
        }
        // SAFETY: use the tap's bus format and create a fresh resampler after every pause.
        let converter = unsafe {
            let format = self.device.engine.inputNode().outputFormatForBus(0);
            AVAudioConverter::initFromFormat_toFormat(
                AVAudioConverter::alloc(),
                &format,
                &*mono().ok_or(NO_INPUT)?,
            )
            .ok_or(NO_INPUT)?
        };
        let (send, chunks) = mpsc::sync_channel(64);
        self.failed.store(false, Relaxed);
        self.device.tap.replace(Some(Feed {
            converter,
            send,
            failed: self.failed.clone(),
        }));
        self.chunks = Some(chunks);
        Ok(())
    }

    fn pause(&mut self) {
        if self.chunks.take().is_some() {
            self.device.tap.replace(None);
        }
    }
}

struct Retry {
    _recognizer: Retained<SFSpeechRecognizer>,
    active: Recognition,
}

impl Retry {
    fn open(pcm: &[u8], repositories: &[String]) -> Result<Self, &'static str> {
        let recognizer = recognizer()?;
        // SAFETY: the request receives exactly one owned, complete mono buffer,
        // and never shares a tap with live dictation.
        unsafe {
            let buffer = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
                AVAudioPCMBuffer::alloc(),
                &*mono().ok_or(REPEAT)?,
                (pcm.len() / 2) as u32,
            )
            .ok_or(REPEAT)?;
            buffer.setFrameLength(buffer.frameCapacity());
            let dest = buffer.int16ChannelData().as_ref().ok_or(REPEAT)?.as_ptr();
            std::ptr::copy_nonoverlapping(pcm.as_ptr(), dest.cast(), pcm.len());
            let (TapRequest(request), active) = recognize(&recognizer, repositories, false);
            request.appendAudioPCMBuffer(&buffer);
            request.endAudio();
            Ok(Self {
                _recognizer: recognizer,
                active,
            })
        }
    }
}

impl Drop for Retry {
    fn drop(&mut self) {
        // SAFETY: owned, already ended, no further buffers can be appended.
        unsafe {
            self.active.task.cancel();
        }
    }
}

#[derive(Default)]
pub(crate) struct Microphone {
    pub apple: Dictation,
    capture: State<Capture>,
    retry: State<Retry>,
}

impl Microphone {
    pub fn level(&self) -> u8 {
        match &self.capture {
            State::Listening(capture) => capture.device.tap.level.load(Relaxed),
            _ => self.apple.level(),
        }
    }
}

impl Source for Microphone {
    fn capture(&mut self) -> Result<(Vec<Chunk>, bool), &'static str> {
        match &mut self.capture {
            State::Waiting(done) if done.try_recv().is_err() => return Ok((Vec::new(), false)),
            State::Disabled => return Ok((Vec::new(), false)),
            State::Listening(capture) => {
                let chunks = capture.chunks.iter().flat_map(|rx| rx.try_iter()).collect();
                if capture.failed.load(Relaxed) {
                    self.capture = State::Start;
                    return Err(REPEAT);
                }
                let changed = capture.device.reopen();
                if changed {
                    self.capture = State::Start;
                } else {
                    capture.resume()?;
                }
                return Ok((chunks, changed));
            }
            _ => {}
        }
        self.capture =
            start(false, Capture::open).inspect_err(|_| self.capture = State::Disabled)?;
        Ok((Vec::new(), false))
    }

    fn retry(&mut self, pcm: &[u8]) -> Result<Option<String>, &'static str> {
        match &self.retry {
            State::Waiting(done) if done.try_recv().is_err() => return Ok(None),
            State::Disabled => return Err(REPEAT),
            State::Listening(retry) => {
                for update in retry.active.results.try_iter() {
                    match update {
                        Update::Text(text, true) => return Ok(Some(text)),
                        Update::Text(_, false) => {}
                        Update::Failed(message) => return Err(message),
                        Update::Restart => return Err(REPEAT),
                    }
                }
                return Ok(None);
            }
            _ => {}
        }
        self.retry = start(true, || Retry::open(pcm, &self.apple.repositories))?;
        Ok(None)
    }

    fn cancel_retry(&mut self) {
        self.retry = State::Start;
    }
}

impl Input for Microphone {
    fn hearing(&self) -> bool {
        self.apple.hearing()
    }
    fn poll(&mut self, now: Instant) -> Option<Heard> {
        self.capture = State::Start;
        self.apple.poll(now)
    }
    fn pause(&mut self, unexpected: bool) {
        if let State::Listening(capture) = &mut self.capture {
            capture.pause();
        }
        self.apple.pause(unexpected);
    }
    fn close(&mut self) {
        self.capture = State::Start;
        self.cancel_retry();
        self.apple.close();
    }
}

#[test]
fn convert_synthetic_stereo_without_an_input_device() {
    // SAFETY: two initialized 100 ms channels in memory, no AVAudioEngine.
    unsafe {
        let source = AVAudioFormat::initStandardFormatWithSampleRate_channels(
            AVAudioFormat::alloc(),
            48000.,
            2,
        )
        .unwrap();
        let buffer = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
            AVAudioPCMBuffer::alloc(),
            &source,
            4800,
        )
        .unwrap();
        buffer.setFrameLength(4800);
        for channel in 0..2 {
            let samples = (*buffer.floatChannelData().add(channel)).as_ptr();
            std::slice::from_raw_parts_mut(samples, 4800).fill(0.5);
        }
        let converter = AVAudioConverter::initFromFormat_toFormat(
            AVAudioConverter::alloc(),
            &source,
            &mono().unwrap(),
        )
        .unwrap();
        let _ = convert(&converter, &buffer).unwrap();
        let pcm = convert(&converter, &buffer).unwrap();
        assert_eq!(pcm.len(), 3200);
        assert!((16380..=16388).contains(&i16::from_le_bytes([pcm[1000], pcm[1001]])));
        assert!(input_level(&buffer) > 0);
    }
}
