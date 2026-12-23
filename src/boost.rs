use std::{
    collections::VecDeque,
    ptr, slice,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use windows::Win32::{
    Foundation::{HANDLE, WAIT_FAILED, WAIT_OBJECT_0},
    Media::{Audio::*, Multimedia::WAVE_FORMAT_IEEE_FLOAT},
    System::{
        Com::CLSCTX_ALL,
        Threading::{
            AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, SetEvent,
            WaitForMultipleObjects,
        },
    },
};

use crate::{
    audio::Audio,
    config::Config,
    dsp::amp,
    master::{Meters, StereoMaster},
    platform::{Apartment, Handle},
};

const CHANNELS: usize = 2;

struct Mmcss(HANDLE);

impl Mmcss {
    fn register() -> Option<Self> {
        let mut task_index = 0;
        unsafe { AvSetMmThreadCharacteristicsW(windows::core::w!("Audio"), &mut task_index).ok() }
            .map(Self)
    }
}

impl Drop for Mmcss {
    fn drop(&mut self) {
        let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct BoostStatus {
    pub running: bool,
    pub frames: u64,
    pub peak: f32,
    pub peak_max: f32,
    pub gain: f32,
    pub requested_gain: f32,
    pub input: Meters,
    pub output: Meters,
    pub discontinuities: u64,
    pub source_name: String,
    pub destination_name: String,
    pub rate: u32,
    pub bypass: bool,
    pub error: Option<String>,
}

pub struct Bridge {
    state: Arc<Mutex<BoostStatus>>,
    stop: Handle,
    bypass: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Bridge {
    pub fn start(config: &Config) -> Result<Self> {
        Self::start_in_mode(config, false)
    }

    pub fn start_in_mode(config: &Config, bypassed: bool) -> Result<Self> {
        let config = config.clone();
        let state = Arc::new(Mutex::new(BoostStatus::default()));
        let stop = new_event()?;
        // Bridge owns the handle until the worker has been joined, including on early errors.
        let stop_raw = stop.0.0 as usize;
        let progress = state.clone();
        let bypass = Arc::new(AtomicBool::new(bypassed));
        let compare = bypass.clone();
        let thread = thread::Builder::new()
            .name("kaudio-wasapi".into())
            .spawn(move || {
                let stop = HANDLE(stop_raw as *mut _);
                while let Err(error) = run(&config, &progress, stop, &compare) {
                    {
                        let mut status = progress.lock().expect("telemetría WASAPI");
                        status.running = false;
                        status.error = Some(format!("{error:#}"));
                    }
                    if unsafe { WaitForMultipleObjects(&[stop], false, 2000) } == WAIT_OBJECT_0 {
                        break;
                    }
                }
            })?;
        Ok(Self {
            state,
            bypass,
            stop,
            thread: Some(thread),
        })
    }

    pub fn compare(&self, bypass: bool) {
        self.bypass.store(bypass, Ordering::Relaxed);
    }

    pub fn status(&self) -> BoostStatus {
        self.state.lock().expect("telemetría WASAPI").clone()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = unsafe { SetEvent(self.stop.0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) struct Stream(pub(crate) IAudioClient);

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Stop();
        }
    }
}

pub(crate) fn stream(
    device: &IMMDevice,
    format: &WAVEFORMATEX,
    duration: i64,
    mut flags: u32,
    event: Option<HANDLE>,
) -> Result<Stream> {
    // WASAPI converts the requested float stereo format to the endpoint mix format.
    let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None)? };
    if event.is_some() {
        flags |= AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
    }
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            duration,
            0,
            format,
            None,
        )?;
        if let Some(event) = event {
            client.SetEventHandle(event)?;
        }
    }
    Ok(Stream(client))
}

fn new_event() -> Result<Handle> {
    Ok(Handle(unsafe {
        CreateEventW(None, false, false, windows::core::PCWSTR::null())?
    }))
}

struct RenderTarget {
    client: Stream,
    render: IAudioRenderClient,
    clock_sync: Option<crate::clock_sync::ClockSync>,
    queue: VecDeque<f32>,
    capacity: usize,
    period: usize,
    fill: usize,
    next_buffer_adjust: Instant,
    started: bool,
}

impl RenderTarget {
    fn open(client: Stream, rate: u32, block: usize) -> Result<Self> {
        let render: IAudioRenderClient = unsafe { client.0.GetService()? };
        let clock_sync = unsafe { client.0.GetService::<IAudioClockAdjustment>() }
            .ok()
            .and_then(|clock| crate::clock_sync::ClockSync::open(clock, rate));
        let capacity = unsafe { client.0.GetBufferSize()? } as usize;
        let mut period_hns = 0_i64;
        unsafe {
            client.0.GetDevicePeriod(Some(&mut period_hns), None)?;
        }
        let period =
            ((period_hns.max(1) as u64 * u64::from(rate)).div_ceil(10_000_000) as usize).max(1);
        Ok(Self {
            client,
            render,
            clock_sync,
            queue: VecDeque::new(),
            capacity,
            period,
            fill: block.max(period).min(capacity),
            next_buffer_adjust: Instant::now() + Duration::from_secs(1),
            started: false,
        })
    }
}

fn open_render(
    device: &IMMDevice,
    format: &WAVEFORMATEX,
    duration: i64,
    event: Option<HANDLE>,
) -> Result<Stream> {
    stream(
        device,
        format,
        duration,
        AUDCLNT_STREAMFLAGS_RATEADJUST,
        event,
    )
    .or_else(|_| stream(device, format, duration, 0, event))
}

fn distribute(
    master: &mut StereoMaster,
    samples: &mut [f32],
    targets: &mut [RenderTarget],
    bypass: bool,
    max_samples: usize,
) -> Result<(f32, f32, u64)> {
    let (peak, gain) = master.process(samples, bypass)?;
    let mut dropped = 0;
    for target in targets {
        let discard = target
            .queue
            .len()
            .saturating_add(samples.len())
            .saturating_sub(max_samples);
        if discard != 0 {
            target.queue.drain(..discard);
            dropped += 1;
        }
        target.queue.extend(samples.iter().copied());
    }
    Ok((peak, gain, dropped))
}

fn run(
    config: &Config,
    state: &Mutex<BoostStatus>,
    stop: HANDLE,
    compare: &AtomicBool,
) -> Result<()> {
    let _apartment = Apartment::open()?;
    let _mmcss = Mmcss::register();
    let audio = Audio::open()?;
    let devices = audio.list_devices()?;
    let source = Audio::choose(&devices, &config.boost_source_device)?;
    let mut output_devices = vec![if config.boost_output_device.trim().is_empty() {
        audio.default_device()?
    } else {
        Audio::choose(&devices, &config.boost_output_device)?
    }];
    if !config.boost_output_device2.trim().is_empty() {
        output_devices.push(Audio::choose(&devices, &config.boost_output_device2)?);
    }
    let source_id = Audio::device_id(&source)?;
    let output_ids = output_devices
        .iter()
        .map(Audio::device_id)
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        output_ids.iter().all(|id| id != &source_id),
        "El origen y las salidas deben ser dispositivos distintos para evitar realimentación."
    );
    ensure!(
        output_ids
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            == output_ids.len(),
        "Selecciona dos salidas diferentes."
    );

    let endpoint_name = |id: &str| {
        devices
            .iter()
            .find(|device| device.id == id)
            .map_or_else(|| id.to_owned(), |device| device.name.clone())
    };
    let source_name = endpoint_name(&source_id);
    let destination_name = output_ids
        .iter()
        .map(|id| endpoint_name(id))
        .collect::<Vec<_>>()
        .join(" + ");
    let rate = config.boost_sample_rate;
    let block = config.boost_block_frames as usize;
    let block_seconds = block as f64 / f64::from(rate);
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: CHANNELS as u16,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let duration = (2.0 * block_seconds * 10_000_000.0) as i64;
    let capture_event = new_event()?;
    let output_events = (0..output_devices.len())
        .map(|_| new_event())
        .collect::<Result<Vec<_>>>()?;
    let event_streams = (|| -> Result<(Stream, Vec<Stream>)> {
        let capture = stream(
            &source,
            &format,
            duration,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            Some(capture_event.0),
        )?;
        let renders = output_devices
            .iter()
            .zip(&output_events)
            .map(|(device, event)| open_render(device, &format, duration, Some(event.0)))
            .collect::<Result<Vec<_>>>()?;
        Ok((capture, renders))
    })();
    let (input, render_streams, event_driven) = match event_streams {
        Ok((capture, renders)) => (capture, renders, true),
        Err(_) => {
            let capture = stream(
                &source,
                &format,
                duration,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                None,
            )
            .context("No se pudo abrir la captura WASAPI")?;
            let renders = output_devices
                .iter()
                .map(|device| {
                    open_render(device, &format, duration, None)
                        .context("No se pudo abrir una salida WASAPI")
                })
                .collect::<Result<Vec<_>>>()?;
            (capture, renders, false)
        }
    };
    let capture: IAudioCaptureClient = unsafe { input.0.GetService()? };
    let mut targets = render_streams
        .into_iter()
        .map(|client| RenderTarget::open(client, rate, block))
        .collect::<Result<Vec<_>>>()?;
    let capacity = targets
        .iter()
        .map(|target| target.capacity)
        .max()
        .unwrap_or(block);
    let max_samples = block.max(capacity).saturating_mul(6 * CHANNELS);
    for target in &mut targets {
        target.queue = VecDeque::with_capacity(max_samples);
    }
    let mut event_handles = Vec::with_capacity(2 + output_events.len());
    event_handles.push(stop);
    event_handles.push(capture_event.0);
    event_handles.extend(output_events.iter().map(|event| event.0));
    let wait_handles = if event_driven {
        event_handles.as_slice()
    } else {
        std::slice::from_ref(&stop)
    };
    let wait_ms = if event_driven {
        100
    } else {
        ((block_seconds / 3.0).clamp(0.002, 0.010) * 1000.0).ceil() as u32
    };
    let desired = amp(config.boost_gain_db);
    let mut master = StereoMaster::new(
        rate,
        desired,
        amp(config.boost_ceiling_db),
        config.master_target_lufs,
    )?;
    let mut progress = BoostStatus {
        running: true,
        source_name,
        destination_name,
        rate,
        gain: desired,
        requested_gain: desired,
        ..BoostStatus::default()
    };

    unsafe { input.0.Start()? };
    *state.lock().expect("telemetría WASAPI") = progress.clone();

    let mut last_packet = Instant::now();
    let mut tail_pending = false;
    let mut next_publish = Instant::now();
    let mut report_peak = 0.0_f32;
    let mut report_gain = desired;
    let mut scratch = Vec::<f32>::with_capacity(block * CHANNELS);
    loop {
        match unsafe { WaitForMultipleObjects(wait_handles, false, wait_ms) } {
            WAIT_OBJECT_0 => return Ok(()),
            WAIT_FAILED => return Err(windows::core::Error::from_thread().into()),
            _ => {}
        }
        let mut received_frames = 0;
        while unsafe { capture.GetNextPacketSize()? } != 0 {
            let mut data = ptr::null_mut();
            let mut frames = 0;
            let mut flags = 0;
            unsafe {
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            }
            last_packet = Instant::now();
            tail_pending = true;
            received_frames += frames as usize;
            let processing = (|| -> Result<()> {
                if flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0
                    && progress.frames != 0
                {
                    progress.discontinuities += 1;
                }
                let packet_samples = frames as usize * CHANNELS;
                let incoming =
                    if !data.is_null() && flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                        Some(unsafe { slice::from_raw_parts(data.cast::<f32>(), packet_samples) })
                    } else {
                        None
                    };
                let mut offset = 0;
                while offset < frames as usize {
                    let chunk_frames = (frames as usize - offset).min(block);
                    let chunk_samples = chunk_frames * CHANNELS;
                    scratch.clear();
                    if let Some(incoming) = incoming {
                        scratch.extend_from_slice(
                            &incoming[offset * CHANNELS..offset * CHANNELS + chunk_samples],
                        );
                    } else {
                        scratch.resize(chunk_samples, 0.0);
                    }
                    progress.bypass = compare.load(Ordering::Relaxed);
                    let (peak, gain, dropped) = distribute(
                        &mut master,
                        &mut scratch,
                        &mut targets,
                        progress.bypass,
                        max_samples,
                    )?;
                    progress.frames += chunk_frames as u64;
                    progress.discontinuities += dropped;
                    report_peak = report_peak.max(peak);
                    report_gain = report_gain.min(gain);
                    progress.peak_max = progress.peak_max.max(peak);
                    offset += chunk_frames;
                }
                Ok(())
            })();
            unsafe { capture.ReleaseBuffer(frames)? };
            processing?;
        }

        if tail_pending
            && last_packet.elapsed() >= Duration::from_secs_f64((3.0 * block_seconds).max(0.035))
        {
            let mut remaining = StereoMaster::lookahead_frames(rate);
            while remaining != 0 {
                let frames = remaining.min(block);
                scratch.clear();
                scratch.resize(frames * CHANNELS, 0.0);
                progress.bypass = compare.load(Ordering::Relaxed);
                let (peak, gain, dropped) = distribute(
                    &mut master,
                    &mut scratch,
                    &mut targets,
                    progress.bypass,
                    max_samples,
                )?;
                progress.frames += frames as u64;
                progress.discontinuities += dropped;
                report_peak = report_peak.max(peak);
                report_gain = report_gain.min(gain);
                progress.peak_max = progress.peak_max.max(peak);
                remaining -= frames;
            }
            tail_pending = false;
        }

        for target in &mut targets {
            let padding = unsafe { target.client.0.GetCurrentPadding()? } as usize;
            if target.started
                && received_frames != 0
                && let Some(sync) = &mut target.clock_sync
            {
                sync.observe(
                    padding + target.queue.len() / CHANNELS,
                    Duration::from_secs_f64(received_frames as f64 / rate as f64),
                );
            }
            if target.started
                && padding == 0
                && target.queue.len() / CHANNELS > target.period
                && Instant::now() >= target.next_buffer_adjust
            {
                target.fill = target
                    .fill
                    .saturating_add(target.period)
                    .min(target.capacity);
                target.next_buffer_adjust = Instant::now() + Duration::from_secs(1);
            }
            let mut remaining = target
                .fill
                .saturating_sub(padding)
                .min(target.queue.len() / CHANNELS);
            let wrote_audio = remaining > 0;
            while remaining != 0 {
                let frames = remaining.min(block);
                let data = unsafe { target.render.GetBuffer(frames as u32)? };
                let outgoing =
                    unsafe { slice::from_raw_parts_mut(data.cast::<f32>(), frames * CHANNELS) };
                let (first, second) = target.queue.as_slices();
                let split = first.len().min(outgoing.len());
                outgoing[..split].copy_from_slice(&first[..split]);
                let tail = outgoing.len() - split;
                outgoing[split..].copy_from_slice(&second[..tail]);
                target.queue.drain(..outgoing.len());
                unsafe { target.render.ReleaseBuffer(frames as u32, 0)? };
                remaining -= frames;
            }
            if !target.started && wrote_audio {
                unsafe { target.client.0.Start()? };
                target.started = true;
            }
        }

        let had_started_output = targets.iter().any(|target| target.started);
        if had_started_output && !tail_pending && last_packet.elapsed() > Duration::from_millis(300)
        {
            for target in &mut targets {
                if target.started
                    && target.queue.is_empty()
                    && unsafe { target.client.0.GetCurrentPadding()? } == 0
                {
                    unsafe {
                        target.client.0.Stop()?;
                        target.client.0.Reset()?;
                    }
                    target.started = false;
                    if let Some(sync) = &mut target.clock_sync {
                        sync.reset();
                    }
                }
            }
            if targets.iter().all(|target| !target.started) {
                master = StereoMaster::new(
                    rate,
                    desired,
                    amp(config.boost_ceiling_db),
                    config.master_target_lufs,
                )?;
            }
        }

        let now = Instant::now();
        if now >= next_publish
            && let Ok(mut view) = state.try_lock()
        {
            (progress.input, progress.output) = master.meters();
            progress.peak = report_peak;
            progress.gain = report_gain;
            *view = progress.clone();
            report_peak = 0.0;
            report_gain = desired;
            next_publish = now + Duration::from_millis(80);
        }
    }
}
