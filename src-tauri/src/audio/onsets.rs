//! Attacks ("hits") in three separate frequency ranges, for the mascot. Each analysis frame is compared with
//! the previous one: only what *rose* counts (spectral flux), against what that range did over the last second,
//! so a quiet and a loud master behave alike. It runs on every frame, and the screen reads running counters:
//! however late it asks, a hit is not lost.

/// Frames the trace keeps (about 6 s), for the graph that shows why a hit did or did not happen.
pub const TRACE_FRAMES: usize = 300;

/// The bins a detector starts with, until the screen sends the ranges set in the controls. For a 2048-sample FFT
/// at 48 kHz: 40-150 Hz, 300-3500 Hz and 5-12 kHz.
const FIRST_BINS: [(usize, usize); 3] = [(2, 7), (13, 150), (214, 513)];
const BIN_HZ: f32 = 48_000.0 / 2048.0;
const LAST_BIN: usize = 1023;

/// The bins centered in a range of frequencies; a range narrower than one takes the nearest. The same rule as
/// `rangeLevel` (src/visualizers/audio-bands.ts).
fn bins_of([low, high]: [f32; 2]) -> (usize, usize) {
    let clamp = |bin: f32| (bin.max(1.0) as usize).min(LAST_BIN);
    let (first, last) = (clamp((low / BIN_HZ).ceil()), clamp((high / BIN_HZ).floor()));
    if last >= first {
        return (first, last + 1);
    }
    let nearest = clamp(((low + high) / 2.0 / BIN_HZ).round());
    (nearest, nearest + 1)
}

/// About a second of frames (one every ~21 ms).
const HISTORY: usize = 43;
/// A hit has to rise this many deviations above the typical rise of the range. Both are medians: the hits
/// themselves barely move them, so a quick run does not raise the line over its own beats.
const DEVIATIONS: f32 = 2.5;
/// ...and reach this much of the recent strongest rise, so that ripples between strong hits do not count...
const OF_PEAK: f32 = 0.25;
/// The quick line also looks at the last ~0.2 s and takes the lower of the two, so that it comes down as soon as
/// the music does and still goes up as the steady one (after the "smallest of" CFAR of radar, with two windows of
/// the past)...
const SHORT: usize = 10;
/// ...and when nothing in the last ~0.5 s reached this much of the old peak, the peak lets go of it faster.
const CALM_UNDER: f32 = 0.5;
const CALM_FRAMES: usize = 25;
const CALM_FALL: f32 = 0.94;
/// ...and at least this much, so that the noise of a quiet passage is not a beat.
const FLUX_FLOOR: f32 = 0.04;
/// Frames between two hits of one range (~107 ms).
const REFRACTORY: u32 = 5;
/// A range whose bins average less than this is silent.
const SILENCE: f32 = 1e-4;
/// How slowly the reference of a full-strength hit comes down, per frame.
const PEAK_FALL: f32 = 0.995;
/// The direct curve is the rise against the recent peak, never against less than this: ripples stay small.
const LEAST_REFERENCE: f32 = 0.3;
/// How much of the direct curve stays from one frame to the next, so that a late reader still sees a spike.
const DRIVE_HOLD: f32 = 0.65;
/// The least a range's loudness has to span for its presence to use the whole scale.
const LEAST_SPAN: f32 = 1.0;

#[derive(Clone, Copy, Default, Debug, serde::Serialize)]
pub struct OnsetBand {
    /// Hits since the app started. The screen compares it with the last one it read.
    pub hits: u32,
    /// How strong the last hit was against the recent ones, 0 to 1.
    pub strength: f32,
    /// How loud the range is now within what it has been doing, 0 to 1.
    pub presence: f32,
    /// The rise itself against the recent ones, 0 to 1, with no line to pass.
    pub drive: f32,
}

/// One analysis frame as the detector saw it.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct OnsetFrame {
    /// Running number of the frame, so that the screen asks only for what it has not seen.
    pub frame: u32,
    /// How much each range rose, what it had to pass, and whether it counted as a hit.
    pub rise: [f32; 3],
    pub threshold: [f32; 3],
    pub hit: [bool; 3],
}

#[derive(Default)]
struct Range {
    previous: Vec<f32>,
    flux: Vec<f32>,
    next: usize,
    since_hit: u32,
    peak: f32,
    low: f32,
    high: f32,
    out: OnsetBand,
}

impl Range {
    /// The last `count` rises, newest first.
    fn latest(&self, count: usize) -> impl Iterator<Item = f32> + '_ {
        let length = self.flux.len();
        // Once the history is full, `next` is the oldest and the newest sits right before it.
        let end = if length < HISTORY { length } else { self.next };
        (1..=count.min(length)).map(move |back| self.flux[(end + length - back) % length])
    }

    /// Answers the rise, the threshold it faced and whether it was a hit.
    fn feed(&mut self, magnitudes: &[f32], quick: bool) -> (f32, f32, bool) {
        let raw = magnitudes.iter().sum::<f32>() / magnitudes.len().max(1) as f32;
        // Compressed, so that a rise counts by how much it is heard rather than by its raw size.
        let now: Vec<f32> = magnitudes.iter().map(|value| (value * 1000.0).ln_1p()).collect();
        let loudness = now.iter().sum::<f32>() / now.len().max(1) as f32;
        let first = self.previous.len() != now.len();
        let rise = if first {
            0.0
        } else {
            now.iter().zip(&self.previous).map(|(a, b)| (a - b).max(0.0)).sum::<f32>() / now.len() as f32
        };
        self.previous = now;

        if first {
            self.low = loudness;
            self.high = loudness;
            self.since_hit = REFRACTORY;
        } else {
            // The edges jump out to a new extreme and drift back slowly.
            self.low = if loudness < self.low { loudness } else { self.low + (loudness - self.low) * 0.01 };
            self.high = if loudness > self.high { loudness } else { self.high + (loudness - self.high) * 0.01 };
        }
        let span = (self.high - self.low).max(LEAST_SPAN);
        self.out.presence = if raw < SILENCE { 0.0 } else { ((loudness - self.low) / span).clamp(0.0, 1.0) };

        let (typical, deviation) = spread(self.flux.clone());
        let mut line = typical + DEVIATIONS * deviation + FLUX_FLOOR;
        if quick && self.flux.len() >= SHORT {
            let (lately, around) = spread(self.latest(SHORT).collect());
            line = line.min(lately + DEVIATIONS * around + FLUX_FLOOR);
            if self.flux.len() >= CALM_FRAMES && self.latest(CALM_FRAMES).fold(rise, f32::max) < CALM_UNDER * self.peak {
                self.peak *= CALM_FALL;
            }
        }
        // The peak before this frame: a rise is not measured against itself.
        let recent = self.peak * PEAK_FALL;
        self.peak = (self.peak * PEAK_FALL).max(rise);
        self.since_hit = self.since_hit.saturating_add(1);
        let direct = if raw < SILENCE { 0.0 } else { (rise / self.peak.max(LEAST_REFERENCE)).min(1.0) };
        self.out.drive = direct.max(self.out.drive * DRIVE_HOLD);
        let threshold = line.max(OF_PEAK * recent);
        let hit = !first && raw >= SILENCE && self.since_hit > REFRACTORY && rise > threshold;
        if hit {
            self.since_hit = 0;
            self.out.hits = self.out.hits.wrapping_add(1);
            self.out.strength = ((rise - typical) / (self.peak - typical).max(1e-6)).clamp(0.15, 1.0);
        }

        if self.flux.len() < HISTORY {
            self.flux.push(rise);
        } else {
            self.flux[self.next] = rise;
            self.next = (self.next + 1) % HISTORY;
        }
        (rise, threshold, hit)
    }
}

fn median(mut values: Vec<f32>) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let middle = values.len() / 2;
    *values.select_nth_unstable_by(middle, f32::total_cmp).1
}

/// The typical value and how far values typically sit from it, both as medians.
fn spread(values: Vec<f32>) -> (f32, f32) {
    let typical = median(values.clone());
    (typical, median(values.into_iter().map(|value| (value - typical).abs()).collect()))
}

pub struct OnsetDetector {
    ranges: [Range; 3],
    bins: [(usize, usize); 3],
    quick: bool,
    trace: std::collections::VecDeque<OnsetFrame>,
    frames: u32,
}

impl Default for OnsetDetector {
    fn default() -> Self {
        Self { ranges: Default::default(), bins: FIRST_BINS, quick: false, trace: Default::default(), frames: 0 }
    }
}

impl OnsetDetector {
    /// The frequencies each of the three listens to. One that changes forgets what it heard and keeps its count.
    pub fn set_ranges_hz(&mut self, hz: [[f32; 2]; 3]) {
        for (index, wanted) in hz.into_iter().map(bins_of).enumerate() {
            if self.bins[index] != wanted {
                self.bins[index] = wanted;
                self.forget(index);
            }
        }
    }

    /// Which line the hits have to pass: the steady one, or the one that also comes down quickly.
    pub fn set_quick_line(&mut self, quick: bool) {
        self.quick = quick;
    }

    fn forget(&mut self, index: usize) {
        let hits = self.ranges[index].out.hits;
        self.ranges[index] = Range::default();
        self.ranges[index].out.hits = hits;
    }

    /// One analysis frame: the magnitude of every FFT bin, already divided by the FFT size.
    pub fn feed(&mut self, bins: &[f32]) {
        let quick = self.quick;
        self.frames = self.frames.wrapping_add(1);
        let mut frame = OnsetFrame { frame: self.frames, rise: [0.0; 3], threshold: [0.0; 3], hit: [false; 3] };
        for (index, (range, (start, end))) in self.ranges.iter_mut().zip(self.bins).enumerate() {
            if let Some(magnitudes) = bins.get(start..end) {
                (frame.rise[index], frame.threshold[index], frame.hit[index]) = range.feed(magnitudes, quick);
            }
        }
        if self.trace.len() >= TRACE_FRAMES {
            self.trace.pop_front();
        }
        self.trace.push_back(frame);
    }

    /// The kept frames that came after `after`.
    pub fn trace_since(&self, after: u32) -> Vec<OnsetFrame> {
        self.trace.iter().filter(|frame| frame.frame > after).copied().collect()
    }

    /// Forgets the music (a new track, a pause) and keeps the counters, so that nothing looks like a new hit.
    pub fn reset(&mut self) {
        for index in 0..self.ranges.len() {
            self.forget(index);
        }
    }

    pub fn snapshot(&self) -> [OnsetBand; 3] {
        std::array::from_fn(|index| self.ranges[index].out)
    }
}

#[cfg(test)]
mod tests {
    use super::OnsetDetector;
    use rustfft::{num_complex::Complex, FftPlanner};

    const RATE: usize = 48_000;
    const SIZE: usize = 2048;

    /// The positions where one range hit.
    fn hit_times(signal: &[f32], range: usize, quick: bool) -> Vec<usize> {
        let mut times = Vec::new();
        run(signal, quick, |end, detector| {
            if detector.trace.back().is_some_and(|frame| frame.hit[range]) {
                times.push(end);
            }
        });
        times
    }

    /// Runs a signal through the same window and hop as the app and answers the hits of each range. Both lines
    /// must agree with what the test expects: this answers the steady one.
    fn hits(signal: &[f32]) -> [u32; 3] {
        run(signal, false, |_, _| {})
    }

    fn run(signal: &[f32], quick: bool, mut each: impl FnMut(usize, &OnsetDetector)) -> [u32; 3] {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(SIZE);
        let mut detector = OnsetDetector::default();
        detector.set_quick_line(quick);
        let mut at = 0;
        while at + SIZE <= signal.len() {
            let mut input: Vec<Complex<f32>> = signal[at..at + SIZE]
                .iter()
                .enumerate()
                .map(|(n, sample)| Complex::new(sample * (0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / SIZE as f32).cos()), 0.0))
                .collect();
            fft.process(&mut input);
            let bins: Vec<f32> = input[..SIZE / 2 + 1].iter().map(|value| value.norm() / SIZE as f32).collect();
            detector.feed(&bins);
            each(at + SIZE, &detector);
            at += SIZE / 2;
        }
        detector.snapshot().map(|band| band.hits)
    }

    /// Short decaying bursts of one tone at a steady tempo, starting after half a second.
    fn clicks(hz: f32, bpm: f32, seconds: f32, gain: f32) -> (Vec<f32>, u32) {
        let step = (RATE as f32 * 60.0 / bpm) as usize;
        let mut signal = vec![0.0; (RATE as f32 * seconds) as usize];
        let mut count = 0;
        let mut start = RATE / 2;
        while start + RATE / 4 < signal.len() {
            for n in 0..RATE / 5 {
                let t = n as f32 / RATE as f32;
                signal[start + n] += gain * (-t * 28.0).exp() * (1.0 - (-t * 900.0).exp()) * (std::f32::consts::TAU * hz * t).sin();
            }
            count += 1;
            start += step;
        }
        (signal, count)
    }

    fn near(found: u32, wanted: u32) -> bool {
        found.abs_diff(wanted) <= 1
    }

    #[test]
    fn each_range_counts_its_own_beat() {
        for (range, hz) in [(0, 70.0), (1, 1000.0), (2, 8000.0)] {
            let (signal, wanted) = clicks(hz, 120.0, 12.0, 0.6);
            let found = hits(&signal);
            assert!(near(found[range], wanted), "{hz} Hz: {found:?}, wanted {wanted}");
            for other in (0..3).filter(|other| *other != range) {
                assert!(found[other] <= 1, "{hz} Hz leaked into {found:?}");
            }
        }
    }

    #[test]
    fn a_quiet_master_beats_like_a_loud_one() {
        let (signal, wanted) = clicks(70.0, 100.0, 12.0, 0.05);
        assert!(near(hits(&signal)[0], wanted), "{:?}, wanted {wanted}", hits(&signal));
    }

    #[test]
    fn the_kick_is_found_under_a_held_chord() {
        let (mut signal, wanted) = clicks(60.0, 128.0, 12.0, 0.5);
        for (n, sample) in signal.iter_mut().enumerate() {
            let t = n as f32 / RATE as f32;
            *sample += [220.0_f32, 440.0, 880.0].iter().map(|hz| 0.15 * (std::f32::consts::TAU * hz * t).sin()).sum::<f32>();
        }
        let found = hits(&signal);
        assert!(near(found[0], wanted), "{found:?}, wanted {wanted}");
    }

    /// Cymbals in a quick run, every other one softer: the run must not raise the line over its own hits.
    #[test]
    fn a_quick_run_does_not_hide_its_own_hits() {
        for bpm in [240.0_f32, 330.0, 420.0] {
            let (mut signal, wanted) = clicks(8000.0, bpm, 12.0, 0.6);
            let step = (RATE as f32 * 60.0 / bpm) as usize;
            for (n, sample) in signal.iter_mut().enumerate() {
                if n >= RATE / 2 && (n - RATE / 2) / step % 2 == 1 {
                    *sample *= 0.45;
                }
            }
            let found = hits(&signal)[2];
            assert!(found * 10 >= wanted * 9 && found <= wanted + 2, "{bpm} bpm: {found} of {wanted}");
        }
    }

    /// A loud passage that stops at once, then soft beats: how many of the soft ones of the first two seconds are
    /// heard, and how many hits the whole soft part has. A faint hiss runs under everything.
    fn after_a_loud_passage(quick: bool) -> (usize, usize, usize) {
        let step = RATE * 60 / 150;
        let drop = RATE * 4;
        let mut signal = vec![0.0_f32; RATE * 10];
        // Noise, like a cymbal: it spreads over the whole range.
        let mut seed = 7_u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as f32 / 32_768.0 - 1.0
        };
        for sample in signal.iter_mut() {
            *sample = noise() * 0.0002;
        }
        let mut starts = Vec::new();
        let mut start = RATE / 2;
        while start + RATE / 4 < signal.len() {
            let loud = start < drop;
            for n in 0..RATE / 5 {
                let t = n as f32 / RATE as f32;
                signal[start + n] += if loud { 0.9 } else { 0.06 } * (-t * 28.0).exp() * (1.0 - (-t * 900.0).exp()) * noise();
            }
            if !loud {
                starts.push(start);
            }
            start += step;
        }
        // The time of each frame that hit, as the position where its window ends.
        let found: Vec<usize> = hit_times(&signal, 2, quick).into_iter().filter(|at| *at > drop + SIZE).collect();
        let heard = |beat: &usize| found.iter().any(|at| *at >= *beat && *at <= *beat + 3 * SIZE / 2);
        let early: Vec<&usize> = starts.iter().filter(|beat| **beat < drop + RATE * 2).collect();
        (early.iter().filter(|beat| heard(beat)).count(), early.len(), found.len().saturating_sub(starts.len()))
    }

    #[test]
    fn the_quick_line_hears_soft_beats_right_after_a_loud_passage() {
        let (steady, wanted, _) = after_a_loud_passage(false);
        let (quick, _, extra) = after_a_loud_passage(true);
        println!("steady {steady}/{wanted}, quick {quick}/{wanted}, extra {extra}");
        assert!(steady < quick, "steady {steady}, quick {quick} of {wanted}");
        assert!(quick + 1 >= wanted, "quick heard {quick} of {wanted}");
        assert!(extra <= 2, "{extra} hits more than there are beats");
    }

    #[test]
    fn the_quick_line_keeps_what_the_steady_one_gets_right() {
        for (range, hz) in [(0, 70.0), (1, 1000.0), (2, 8000.0)] {
            let (signal, wanted) = clicks(hz, 120.0, 12.0, 0.6);
            let found = run(&signal, true, |_, _| {});
            assert!(near(found[range], wanted), "{hz} Hz: {found:?}, wanted {wanted}");
        }
        let tone: Vec<f32> = (0..RATE * 4).map(|n| 0.5 * (std::f32::consts::TAU * 1000.0 * n as f32 / RATE as f32).sin()).collect();
        assert_eq!(run(&tone, true, |_, _| {}), [0, 0, 0]);
        assert_eq!(run(&vec![0.0; RATE * 2], true, |_, _| {}), [0, 0, 0]);
    }

    #[test]
    fn a_held_tone_and_silence_do_not_beat() {
        let tone: Vec<f32> = (0..RATE * 4).map(|n| 0.5 * (std::f32::consts::TAU * 1000.0 * n as f32 / RATE as f32).sin()).collect();
        assert_eq!(hits(&tone), [0, 0, 0]);
        assert_eq!(hits(&vec![0.0; RATE * 2]), [0, 0, 0]);
    }

    #[test]
    fn the_trace_explains_every_hit_and_stays_bounded() {
        let mut detector = OnsetDetector::default();
        for n in 0..super::TRACE_FRAMES + 50 {
            detector.feed(&vec![if n % 20 == 0 { 0.05 } else { 0.001 }; SIZE / 2 + 1]);
        }
        let trace = detector.trace_since(0);
        assert_eq!(trace.len(), super::TRACE_FRAMES);
        assert!(trace.iter().any(|frame| frame.hit[0]));
        assert!(trace.iter().all(|frame| !frame.hit[0] || frame.rise[0] > frame.threshold[0]));
        let last = trace.last().unwrap().frame;
        assert!(detector.trace_since(last).is_empty());
        assert_eq!(detector.trace_since(last - 3).len(), 3);
    }

    #[test]
    fn the_direct_curve_jumps_with_a_hit_and_falls_after_it() {
        let mut detector = OnsetDetector::default();
        let quiet = vec![0.0002; SIZE / 2 + 1];
        for _ in 0..20 {
            detector.feed(&quiet);
        }
        assert!(detector.snapshot()[0].drive < 0.05);
        detector.feed(&vec![0.05; SIZE / 2 + 1]);
        assert!(detector.snapshot()[0].drive > 0.9);
        for _ in 0..10 {
            detector.feed(&vec![0.05; SIZE / 2 + 1]);
        }
        assert!(detector.snapshot()[0].drive < 0.05);
    }

    #[test]
    fn listens_to_the_frequencies_it_is_given() {
        assert_eq!(super::bins_of([40.0, 150.0]), (2, 7));
        assert_eq!(super::bins_of([20.0, 250.0]), (1, 11));
        assert_eq!(super::bins_of([60.0, 65.0]), (3, 4));
        assert_eq!(super::bins_of([20.0, 40_000.0]), (1, 1024));
        let mut detector = OnsetDetector::default();
        detector.set_ranges_hz([[900.0, 1100.0], [40.0, 150.0], [5000.0, 12000.0]]);
        let mut quiet = vec![0.0; SIZE / 2 + 1];
        detector.feed(&quiet);
        quiet[43] = 0.2; // about 1 kHz
        detector.feed(&quiet);
        assert_eq!(detector.snapshot().map(|band| band.hits), [1, 0, 0]);
        detector.set_ranges_hz([[5000.0, 12000.0], [900.0, 1100.0], [40.0, 150.0]]);
        assert_eq!(detector.snapshot().map(|band| band.hits), [1, 0, 0]);
    }

    #[test]
    fn forgetting_the_music_keeps_the_counters() {
        let mut detector = OnsetDetector::default();
        detector.feed(&vec![0.0; SIZE / 2 + 1]);
        detector.feed(&vec![0.01; SIZE / 2 + 1]);
        let before = detector.snapshot().map(|band| band.hits);
        assert_eq!(before, [1, 1, 1]);
        detector.reset();
        assert_eq!(detector.snapshot().map(|band| band.hits), before);
    }
}
