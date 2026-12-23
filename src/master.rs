//! Stereo master for an explicitly routed output. The two 2.5-ms buffers keep
//! peak detection independent of the size of a WASAPI packet.
use crate::dsp::{amp, db};
use anyhow::Result;
use ebur128::{EbuR128, Mode};

#[derive(Default, Clone, Copy, PartialEq)]
pub struct Meters {
    pub momentary: Option<f32>,
    pub short_term: Option<f32>,
    pub true_peak: Option<f32>,
}

fn loudness(value: Result<f64, ebur128::Error>) -> Option<f32> {
    value.ok().filter(|v| v.is_finite()).map(|v| v as f32)
}

fn read_meter(meter: &EbuR128, frames: u64, rate: u32, peak: f64) -> Meters {
    Meters {
        momentary: (frames >= u64::from(rate) * 4 / 10)
            .then(|| loudness(meter.loudness_momentary()))
            .flatten(),
        short_term: (frames >= u64::from(rate) * 3)
            .then(|| loudness(meter.loudness_shortterm()))
            .flatten(),
        true_peak: (peak > 0.0).then(|| db(peak as f32)),
    }
}

fn peak(meter: &EbuR128) -> Result<f64> {
    Ok(meter.prev_true_peak(0)?.max(meter.prev_true_peak(1)?))
}

pub struct StereoMaster {
    input: EbuR128,
    output: EbuR128,
    rate: u32,
    frames: u64,
    cursor: usize,
    incoming: Vec<f32>,
    pending: Vec<f32>,
    ready: Vec<f32>,
    previous_peak: f32,
    pending_peak: f32,
    gain: f32,
    trim_db: f32,
    wanted_db: f32,
    next_loudness: u64,
    target: Option<f32>,
    desired: f32,
    ceiling: f32,
    input_peak: f64,
    output_peak: f64,
}

impl StereoMaster {
    pub fn lookahead_frames(rate: u32) -> usize {
        2 * (rate as usize).div_ceil(400)
    }

    pub fn new(rate: u32, desired: f32, ceiling: f32, target: Option<f32>) -> Result<Self> {
        let count = Self::lookahead_frames(rate);
        let mode = Mode::S | Mode::TRUE_PEAK;
        Ok(Self {
            input: EbuR128::new(2, rate, mode)?,
            output: EbuR128::new(2, rate, mode)?,
            rate,
            frames: 0,
            cursor: 0,
            incoming: vec![0.0; count],
            pending: vec![0.0; count],
            ready: vec![0.0; count],
            previous_peak: 0.0,
            pending_peak: 0.0,
            gain: 1.0,
            trim_db: 0.0,
            wanted_db: 0.0,
            next_loudness: u64::from(rate) * 3,
            target,
            desired,
            // Interpolation filters used by external meters differ at abrupt edges.
            // Reserve 0.8 dB at the ceiling while keeping quiet input bit-transparent.
            ceiling: ceiling * amp(-0.8),
            input_peak: 0.0,
            output_peak: 0.0,
        })
    }

    pub fn meters(&mut self) -> (Meters, Meters) {
        let input = read_meter(&self.input, self.frames, self.rate, self.input_peak);
        let output = read_meter(&self.output, self.frames, self.rate, self.output_peak);
        self.input_peak = 0.0;
        self.output_peak = 0.0;
        (input, output)
    }

    pub fn process(&mut self, samples: &mut [f32], bypass: bool) -> Result<(f32, f32)> {
        let mut max_sample = 0.0_f32;
        let mut minimum_gain = self.gain;
        for sample in samples {
            self.incoming[self.cursor] = if sample.is_finite() { *sample } else { 0.0 };
            *sample = self.ready[self.cursor];
            max_sample = max_sample.max(sample.abs());
            self.cursor += 1;
            if self.cursor == self.ready.len() {
                self.cursor = 0;
                self.complete_quantum(bypass)?;
                minimum_gain = minimum_gain.min(self.gain);
            }
        }
        Ok((max_sample, minimum_gain))
    }

    fn complete_quantum(&mut self, bypass: bool) -> Result<()> {
        self.input.add_frames_f32(&self.incoming)?;
        let measured = peak(&self.input)?;
        self.input_peak = self.input_peak.max(measured);
        let quantum = self.incoming.len() / 2;
        let seconds = quantum as f32 / self.rate as f32;
        self.frames += quantum as u64;
        if let Some(target) = self.target
            && self.frames >= self.next_loudness
        {
            self.wanted_db = loudness(self.input.loudness_shortterm())
                .map_or(0.0, |measured| (target - measured).clamp(-48.0, 0.0));
            self.next_loudness = self.frames + u64::from(self.rate) / 10;
        }
        let wanted_db = if bypass { 0.0 } else { self.wanted_db };
        self.trim_db += (wanted_db - self.trim_db).clamp(-seconds * 4.0, seconds * 1.5);
        // The interpolator can report peaks on either side of a block boundary.
        let current_peak =
            (measured as f32).max(self.incoming.iter().fold(0.0_f32, |m, x| m.max(x.abs())));
        let neighborhood = self.pending_peak.max(current_peak).max(self.previous_peak);
        let cap = self.ceiling / neighborhood.max(1e-12);
        let target = if bypass {
            1.0
        } else {
            self.desired * amp(self.trim_db)
        };
        let end = if cap < self.gain {
            cap.min(target)
        } else {
            (self.gain + (target - self.gain) * -(-seconds / 0.18).exp_m1()).min(cap)
        };
        // The previous quantum already anticipated the pending block's peak.
        let start = self.gain.min(self.ceiling / self.pending_peak.max(1e-12));
        for (index, (src, dst)) in self
            .pending
            .as_chunks::<2>()
            .0
            .iter()
            .zip(self.ready.as_chunks_mut::<2>().0.iter_mut())
            .enumerate()
        {
            let gain = start + (end - start) * ((index + 1) as f32 / quantum as f32);
            dst[0] = src[0] * gain;
            dst[1] = src[1] * gain;
        }
        self.output.add_frames_f32(&self.ready)?;
        self.output_peak = self.output_peak.max(peak(&self.output)?);
        self.gain = end;
        self.previous_peak = self.pending_peak;
        self.pending_peak = current_peak;
        std::mem::swap(&mut self.incoming, &mut self.pending);
        Ok(())
    }
}
