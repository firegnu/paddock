//! Separate output graph. Only a per-utterance counter crosses into the completion block.
use super::loudness::Loudness;
use crate::voice::output::Player;
use block2::RcBlock;
use objc2::{AnyThread, rc::Retained};
use objc2_avf_audio::{
    AVAudioEngine, AVAudioFormat, AVAudioPCMBuffer, AVAudioPlayerNode,
    AVAudioPlayerNodeCompletionCallbackType as Completion,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Playback(Option<Graph>);

struct Graph {
    engine: Retained<AVAudioEngine>,
    node: Retained<AVAudioPlayerNode>,
    format: Retained<AVAudioFormat>,
    scheduled: usize,
    played: Arc<AtomicUsize>,
    end: Instant,
    loudness: Loudness,
}

impl Graph {
    fn open() -> Option<Self> {
        // SAFETY: build and start a fresh graph on the main thread. The mixer converts
        // the player's mono float format to the output device's format.
        unsafe {
            let engine = AVAudioEngine::new();
            let node = AVAudioPlayerNode::new();
            let format = AVAudioFormat::initStandardFormatWithSampleRate_channels(
                AVAudioFormat::alloc(),
                24000.,
                1,
            )?;
            engine.attachNode(&node);
            engine.connect_to_format(&node, &engine.mainMixerNode(), Some(&format));
            engine.startAndReturnError().ok()?;
            Some(Self {
                engine,
                node,
                format,
                scheduled: 0,
                played: Arc::default(),
                end: Instant::now(),
                loudness: Loudness::default(),
            })
        }
    }

    /// How far the player has got, in seconds of its own time, which goes on while it has nothing
    /// to play; `None` before it plays.
    fn time(&self) -> Option<f64> {
        // SAFETY: query this player's own timeline on the main thread.
        unsafe {
            let time = self.node.lastRenderTime()?;
            let time = self.node.playerTimeForNodeTime(&time)?;
            time.isSampleTimeValid()
                .then(|| time.sampleTime() as f64 / time.sampleRate())
        }
    }

    fn schedule(&mut self, pcm: &[u8]) -> Option<()> {
        let frames = pcm.len() / 2;
        let now = self.time().unwrap_or(0.0);
        // SAFETY: validated s16le block, one float channel with room for exactly frames.
        // The node retains scheduled buffers and copies the block until completion.
        unsafe {
            if !self.engine.isRunning() {
                return None;
            }
            let buffer = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
                AVAudioPCMBuffer::alloc(),
                &self.format,
                frames as u32,
            )?;
            buffer.setFrameLength(frames as u32);
            let samples = std::slice::from_raw_parts_mut(
                buffer.floatChannelData().as_ref()?.as_ptr(),
                frames,
            );
            for (out, bytes) in samples.iter_mut().zip(pcm.chunks_exact(2)) {
                *out = f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32768.;
            }
            let played = self.played.clone();
            let completion = RcBlock::new(move |kind: Completion| {
                if kind == Completion::DataPlayedBack {
                    played.fetch_add(1, Relaxed);
                }
            });
            self.node
                .scheduleBuffer_completionCallbackType_completionHandler(
                    &buffer,
                    Completion::DataPlayedBack,
                    RcBlock::as_ptr(&completion),
                );
            if self.scheduled == 0 {
                self.node.play();
            }
            self.scheduled += 1;
            self.end =
                self.end.max(Instant::now()) + Duration::from_secs_f64(frames as f64 / 24000.);
        }
        self.loudness.push(pcm, now);
        Some(())
    }
}

impl Drop for Graph {
    fn drop(&mut self) {
        // SAFETY: main thread only. Callbacks from stop retain only this graph's counter.
        unsafe {
            self.node.stop();
            self.engine.stop();
        }
    }
}

impl Player for Playback {
    fn push(&mut self, pcm: &[u8]) -> bool {
        if self.0.is_none() {
            self.0 = Graph::open();
        }
        self.0
            .as_mut()
            .and_then(|graph| graph.schedule(pcm))
            .is_some()
    }

    fn audible(&self) -> bool {
        self.0.as_ref().is_some_and(|graph| {
            // SAFETY: query the same player's timeline, including a partially played first buffer.
            graph.played.load(Relaxed) != 0
                || unsafe {
                    graph
                        .node
                        .lastRenderTime()
                        .and_then(|time| graph.node.playerTimeForNodeTime(&time))
                        .is_some_and(|time| {
                            time.isSampleTimeValid()
                                && time.sampleTime() as f64
                                    > time.sampleRate() * graph.node.outputPresentationLatency()
                        })
                }
        })
    }

    fn failed(&self) -> bool {
        // SAFETY: a route change can halt the output graph without a final callback.
        self.0.as_ref().is_some_and(|graph| {
            !unsafe { graph.engine.isRunning() }
                || (!self.drained() && graph.end.elapsed() >= Duration::from_secs(3))
        })
    }

    fn level(&self) -> Option<f32> {
        let graph = self.0.as_ref()?;
        // SAFETY: a getter of the same player. What it renders now is heard this much later.
        let late = unsafe { graph.node.outputPresentationLatency() };
        Some(graph.loudness.at(graph.time()? - late))
    }

    fn drained(&self) -> bool {
        self.0
            .as_ref()
            .is_none_or(|graph| graph.scheduled == graph.played.load(Relaxed))
    }

    fn stop(&mut self) {
        self.0 = None;
    }
}
