//! How loud each moment of what the player was given is, by the player's own time (P5-206): what
//! is heard now was given to it a while ago.
use crate::voice_wave::loud;

/// Samples in a second, and in the shortest moment told apart (20 ms).
const RATE: f64 = 24000.0;
const MOMENT: usize = 480;
/// As loud as speech gets, as the root of its mean square.
const LOUDEST: f32 = 0.2;

#[derive(Default)]
pub(super) struct Loudness {
    /// When each block begins, and how loud its moments are.
    blocks: Vec<(f64, Vec<f32>)>,
    /// When the last one is over.
    end: f64,
}

impl Loudness {
    /// Takes in a block given to the player at `now`: it plays after those before it, or at once
    /// if they are over.
    pub fn push(&mut self, pcm: &[u8], now: f64) {
        let start = self.end.max(now);
        let moments = pcm.chunks(2 * MOMENT).map(|moment| {
            let samples = moment.chunks_exact(2);
            let count = samples.len().max(1) as f32;
            let energy: f32 = samples
                .map(|bytes| {
                    (f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32768.0).powi(2)
                })
                .sum();
            loud((energy / count).sqrt() / LOUDEST)
        });
        self.blocks.push((start, moments.collect()));
        self.end = start + (pcm.len() / 2) as f64 / RATE;
    }

    /// How loud it is at `time`, from 0 to 1; silent between two blocks and after the last.
    pub fn at(&self, time: f64) -> f32 {
        let block = self.blocks.iter().rfind(|(start, _)| *start <= time);
        let moment = block.and_then(|(start, moments)| {
            moments.get(((time - start) * RATE / MOMENT as f64) as usize)
        });
        moment.copied().unwrap_or(0.0)
    }
}

#[test]
fn the_loudness_is_that_of_what_plays_not_of_what_was_given_last() {
    let block = |value: i16, moments: usize| value.to_le_bytes().repeat(MOMENT * moments);
    let mut loudness = Loudness::default();
    // Half a second loud, half quiet, given at once and before anything plays.
    loudness.push(&block(6000, 25), 0.0);
    loudness.push(&block(600, 25), 0.0);
    let (loud, quiet) = (loudness.at(0.25), loudness.at(0.75));
    assert!(loud > 0.9 && quiet > 0.1 && quiet < 0.3, "{loud} {quiet}");
    assert_eq!((loudness.at(-0.1), loudness.at(0.0)), (0.0, loud));
    assert_eq!((loudness.at(0.499), loudness.at(0.501)), (loud, quiet));
    assert_eq!(loudness.at(1.01), 0.0);
    // The next one came late: it plays from when it came, not from where the last ended.
    loudness.push(&block(6000, 5), 1.5);
    assert_eq!((loudness.at(1.2), loudness.at(1.45)), (0.0, 0.0));
    assert_eq!((loudness.at(1.55), loudness.at(1.61)), (loud, 0.0));
    // A block need not be whole moments long.
    loudness.push(&6000i16.to_le_bytes().repeat(100), 1.6);
    assert!((loudness.at(1.603) - loud).abs() < 1e-3);
}
