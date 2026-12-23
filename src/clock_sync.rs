use std::{
    sync::mpsc::{self, SyncSender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::platform::Apartment;
use windows::{Win32::Media::Audio::IAudioClockAdjustment, core::AgileReference};

// The control thread owns the COM proxy. SetSampleRate can block and must
// stay off the WASAPI packet-processing thread.
pub(crate) struct ClockSync {
    sender: Option<SyncSender<f32>>,
    worker: Option<JoinHandle<()>>,
    rate: u32,
    last: Instant,
    average: f64,
    reference: Option<f64>,
    observed_seconds: f64,
    requested_ppm: f64,
}

impl ClockSync {
    pub(crate) fn open(clock: IAudioClockAdjustment, rate: u32) -> Option<Self> {
        let reference = AgileReference::new(&clock).ok()?;
        let (sender, receiver) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("kaudio-clock".into())
            .spawn(move || {
                let Ok(_apartment) = Apartment::open() else {
                    return;
                };
                let Ok(clock) = reference.resolve() else {
                    return;
                };
                while let Ok(rate) = receiver.recv() {
                    if unsafe { clock.SetSampleRate(rate) }.is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            sender: Some(sender),
            worker: Some(worker),
            rate,
            last: Instant::now(),
            average: 0.0,
            reference: None,
            observed_seconds: 0.0,
            requested_ppm: 0.0,
        })
    }

    pub(crate) fn reset(&mut self) {
        self.reference = None;
        self.observed_seconds = 0.0;
        self.requested_ppm = 0.0;
        self.last = Instant::now();
        if let Some(sender) = &self.sender {
            let _ = sender.try_send(self.rate as f32);
        }
    }

    // Sample at capture packet boundaries so render event cadence does not bias the measurement.
    pub(crate) fn observe(&mut self, frames: usize, elapsed: Duration) {
        let seconds = elapsed.as_secs_f64().min(0.1);
        if self.observed_seconds == 0.0 {
            self.average = frames as f64;
        }
        self.observed_seconds += seconds;
        self.average += (frames as f64 - self.average) * -(-seconds / 2.0).exp_m1();
        if self.observed_seconds < 3.0 || self.last.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last = Instant::now();
        let target = *self.reference.get_or_insert(self.average);
        let ppm = ((self.average - target) / self.rate as f64 * 100_000.0).clamp(-800.0, 800.0);
        self.requested_ppm += (ppm - self.requested_ppm).clamp(-80.0, 80.0);
        if let Some(sender) = &self.sender {
            let _ = sender.try_send((self.rate as f64 * (1.0 + self.requested_ppm * 1e-6)) as f32);
        }
    }
}

impl Drop for ClockSync {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
