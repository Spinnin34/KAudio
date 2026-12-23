use crate::{
    audio::Audio,
    boost::stream,
    config::Config,
    dsp::{amp, db, smooth},
    master::StereoMaster,
    mix::{OutputMix, Role},
    platform::Apartment,
};
use anyhow::Result;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::Win32::Media::{Audio::*, Multimedia::WAVE_FORMAT_IEEE_FLOAT};

const RATE: u32 = 24000;
const BLOCK: usize = 240;

pub(crate) struct Preview {
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<()>>>,
}
impl Preview {
    pub fn start(config: Config, balanced: bool, english: bool) -> Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let worker = thread::Builder::new()
            .name("kaudio-preview".into())
            .spawn(move || play(&config, balanced, english, &stop))?;
        Ok(Self {
            cancel,
            worker: Some(worker),
        })
    }
    pub fn finish(&mut self) -> Option<Result<()>> {
        if !self.worker.as_ref()?.is_finished() {
            return None;
        }
        self.worker.take().map(|worker| {
            worker
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Preview interrupted")))
        })
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn play(config: &Config, balanced: bool, english: bool, stop: &AtomicBool) -> Result<()> {
    let _com = Apartment::open()?;
    let audio = Audio::open()?;
    let device = if config.boost_output_device.is_empty() {
        audio.default_device()?
    } else {
        Audio::choose(&audio.list_devices()?, &config.boost_output_device)?
    };
    let fmt = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let client = stream(&device, &fmt, 400000, 0, None)?;
    let render: IAudioRenderClient = unsafe { client.0.GetService()? };
    let capacity = unsafe { client.0.GetBufferSize()? };
    let mut master = StereoMaster::new(
        RATE,
        1.0,
        amp(config.boost_ceiling_db.min(-6.0)),
        if balanced {
            config.master_target_lufs
        } else {
            None
        },
    )?;
    let voice: &[u8] = if english {
        include_bytes!("../assets/preview-en.pcm")
    } else {
        include_bytes!("../assets/preview-es.pcm")
    };
    let intro = RATE as usize * 3 / 4;
    let end = intro + voice.len() / 2 + intro;
    let mut mix = OutputMix::default();
    let mut music_db = 0.0;
    let mut position = 0;
    while !stop.load(Ordering::Relaxed) {
        let padding = unsafe { client.0.GetCurrentPadding()? };
        if position >= end {
            if padding == 0 {
                break;
            }
        } else if capacity - padding >= BLOCK as u32 {
            let mut speech = [0.0_f32; BLOCK];
            for (i, sample) in speech.iter_mut().enumerate() {
                if let Some(bytes) = (position + i)
                    .checked_sub(intro)
                    .and_then(|idx| voice.get(idx * 2..idx * 2 + 2))
                {
                    *sample = f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 65536.0;
                }
            }
            let level = db(speech.iter().fold(0.0_f32, |max, s| max.max(s.abs())));
            mix.begin();
            mix.observe("speech", Role::Foreground, level, level);
            mix.observe("music", Role::Background, -23.0, -23.0);
            mix.update(10.0, config);
            let (duck, crowd) = mix.adjustments("music", config);
            let target = if balanced { duck.min(crowd) } else { 0.0 };
            let next_db = smooth(
                music_db,
                target,
                10.0,
                if target < music_db {
                    160.0
                } else {
                    config.priority_release_ms
                },
            );
            let mut samples = [0.0; BLOCK * 2];
            for (i, stereo) in samples.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let t = (position + i) as f32 / RATE as f32;
                let phase = t * std::f32::consts::TAU;
                let note = [196.0, 246.94, 293.66, 246.94][(t * 2.0) as usize % 4];
                let pulse = (1.0 - (-60.0 * (t % 0.5)).exp()) * (-5.5 * (t % 0.5)).exp();
                let fade = (t * 9.0).min(1.0)
                    * (end.saturating_sub(position + i) as f32 / (RATE as f32 * 0.35)).min(1.0);
                let gain = amp(music_db + (next_db - music_db) * i as f32 / BLOCK as f32) * fade;
                let bed = (phase * 98.0).sin() * 0.023 + (phase * note).sin() * pulse * 0.073;
                stereo[0] = speech[i] + gain * bed;
                stereo[1] = speech[i] + gain * (bed + 0.012 * (phase * 392.0).sin() * pulse);
            }
            music_db = next_db;
            master.process(&mut samples, false)?;
            let ptr = unsafe { render.GetBuffer(BLOCK as u32)? };
            unsafe {
                std::ptr::copy_nonoverlapping(samples.as_ptr(), ptr.cast(), samples.len());
                render.ReleaseBuffer(BLOCK as u32, 0)?;
                if position == 0 {
                    client.0.Start()?;
                }
            }
            position += BLOCK;
            continue;
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
