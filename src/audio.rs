use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, mpsc::Sender},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{
            Endpoints::{IAudioEndpointVolume, IAudioMeterInformation},
            *,
        },
        System::Com::StructuredStorage::PropVariantToStringAlloc,
        System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
    },
    core::{GUID, Interface, PWSTR},
};

use crate::{
    apps::{self, App},
    config::Ledger,
    dsp::{SILENCE_DB, db},
    engine::Command,
    mix::{ChannelMix, Gain},
    watch::{DeviceWatch, SessionWatch},
};

const EVENT_CONTEXT: GUID = GUID::from_u128(0xf4c8a9ad_b2f3_40b9_824c_90b21299af13);
const VOLUME_EPSILON: f32 = 0.0005;
/// Una aplicación callada se consulta con menos frecuencia para ahorrar trabajo.
const QUIET_AFTER: Duration = Duration::from_secs(3);
/// Espera tras un cambio ajeno, para no pelear con quien esté arrastrando el control.
const EXTERNAL_PAUSE: Duration = Duration::from_millis(400);
const QUIET_INTERVAL: Duration = Duration::from_millis(240);

fn take_string(value: PWSTR) -> Result<String> {
    // Audio API strings are allocated by COM and owned by the caller.
    let text = unsafe { value.to_string() };
    unsafe { CoTaskMemFree(Some(value.0.cast())) };
    Ok(text?)
}

pub struct Device {
    pub id: String,
    pub name: String,
    pub raw: IMMDevice,
}

#[derive(Default)]
pub struct Outputs {
    entries: HashMap<String, Endpoint>,
    default: Option<String>,
}

struct Endpoint {
    name: String,
    manager: IAudioSessionManager2,
    volume: Option<IAudioEndpointVolume>,
    _watch: Option<SessionWatch>,
}

impl Outputs {
    pub fn default_name(&self) -> &str {
        self.default
            .as_ref()
            .and_then(|id| self.entries.get(id))
            .map_or("", |endpoint| endpoint.name.as_str())
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    fn select(&self, selected: Option<&str>) -> Option<&Endpoint> {
        match selected {
            Some(selector) => self.entries.get(selector).or_else(|| {
                let mut matching = self
                    .entries
                    .values()
                    .filter(|ep| ep.name.eq_ignore_ascii_case(selector));
                let unique = matching.next();
                if matching.next().is_some() {
                    None
                } else {
                    unique
                }
            }),
            None => self.default.as_ref().and_then(|id| self.entries.get(id)),
        }
    }

    pub fn limit(
        &self,
        percent: u8,
        selected: Option<&str>,
        additional: Option<&str>,
    ) -> Result<f32> {
        let first = self
            .select(selected)
            .context("No se puede limitar el volumen de la salida elegida")?;
        let second = additional
            .map(|selector| {
                self.select(Some(selector))
                    .context("No se puede limitar el volumen de la segunda salida")
            })
            .transpose()?;
        let endpoints = std::iter::once(first).chain(second);
        let mut volumes = Vec::new();
        for endpoint in endpoints {
            let volume = endpoint
                .volume
                .as_ref()
                .context("No se puede limitar el volumen de una salida elegida")?;
            volumes.push((volume, unsafe { volume.GetMasterVolumeLevelScalar()? }));
        }
        let limit = f32::from(percent) / 100.0;
        let mut first_value = volumes[0].1;
        for (index, (volume, value)) in volumes.into_iter().enumerate() {
            let applied = if value > limit + 0.0005 {
                // Never change mute or raise the endpoint volume, including when the cap is removed.
                unsafe {
                    volume.SetMasterVolumeLevelScalar(limit, &EVENT_CONTEXT)?;
                }
                let applied = unsafe { volume.GetMasterVolumeLevelScalar()? };
                anyhow::ensure!(
                    applied <= limit + 0.005,
                    "La salida de Windows devolvió un volumen superior al límite."
                );
                applied
            } else {
                value
            };
            if index == 0 {
                first_value = applied;
            }
        }
        Ok(first_value)
    }
}

fn device_name(device: &IMMDevice) -> Result<String> {
    use windows::Win32::System::Com::{STGM_READ, StructuredStorage::PropVariantClear};
    let store = unsafe { device.OpenPropertyStore(STGM_READ)? };
    let mut property = unsafe { store.GetValue(&PKEY_Device_FriendlyName)? };
    let value = unsafe { PropVariantToStringAlloc(&property) }
        .map_err(anyhow::Error::from)
        .and_then(take_string);
    unsafe {
        let _ = PropVariantClear(&mut property);
    }
    value
}

pub struct Audio {
    devices: IMMDeviceEnumerator,
    wake: Option<Sender<Command>>,
    _watch: Option<DeviceWatch>,
}

impl Audio {
    pub fn open() -> Result<Self> {
        let devices = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        Ok(Self {
            devices,
            wake: None,
            _watch: None,
        })
    }

    /// Avisa al motor en cuanto Windows crea una sesión o cambia de dispositivo.
    pub(crate) fn open_watched(wake: Sender<Command>) -> Result<Self> {
        let mut audio = Self::open()?;
        audio._watch = DeviceWatch::register(&audio.devices, wake.clone()).ok();
        audio.wake = Some(wake);
        Ok(audio)
    }

    pub fn default_device(&self) -> Result<IMMDevice> {
        Ok(unsafe { self.devices.GetDefaultAudioEndpoint(eRender, eMultimedia)? })
    }

    pub fn list_devices(&self) -> Result<Vec<Device>> {
        let collection = unsafe {
            self.devices
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?
        };
        let mut devices = Vec::new();
        for index in 0..unsafe { collection.GetCount()? } {
            if let Ok(raw) = unsafe { collection.Item(index) }
                && let Ok(id) = Self::device_id(&raw)
            {
                let name = device_name(&raw).unwrap_or_else(|_| id.clone());
                devices.push(Device { id, name, raw });
            }
        }
        Ok(devices)
    }

    pub fn choose(devices: &[Device], selector: &str) -> Result<IMMDevice> {
        let selector = selector.trim();
        if let Some(device) = devices
            .iter()
            .find(|device| device.id.eq_ignore_ascii_case(selector))
        {
            return Ok(device.raw.clone());
        }
        let mut matches = devices
            .iter()
            .filter(|device| device.name.eq_ignore_ascii_case(selector));
        let device = matches
            .next()
            .with_context(|| format!("Dispositivo de audio no disponible: {selector}"))?;
        if matches.next().is_some() {
            bail!(
                "Varios dispositivos se llaman «{selector}». Usa el identificador de un dispositivo."
            );
        }
        Ok(device.raw.clone())
    }

    pub fn device_id(device: &IMMDevice) -> Result<String> {
        take_string(unsafe { device.GetId()? })
    }

    pub fn refresh(
        &self,
        outputs: &mut Outputs,
        sessions: &mut HashMap<String, Session>,
        ledger: &mut Ledger,
    ) -> Result<()> {
        let collection = unsafe {
            self.devices
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?
        };
        outputs.default = self
            .default_device()
            .and_then(|device| Self::device_id(&device))
            .ok();
        let mut connected = HashSet::new();
        let mut failed = HashSet::new();
        let mut present = HashSet::new();
        for index in 0..unsafe { collection.GetCount()? } {
            let Ok(device) = (unsafe { collection.Item(index) }) else {
                continue;
            };
            let Ok(id) = Self::device_id(&device) else {
                continue;
            };
            connected.insert(id.clone());
            if !outputs.entries.contains_key(&id) {
                let Ok(manager) =
                    (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
                else {
                    failed.insert(id);
                    continue;
                };
                let name = device_name(&device).unwrap_or_else(|_| "Salida de Windows".into());
                let volume =
                    unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }.ok();
                let watch = self
                    .wake
                    .clone()
                    .and_then(|wake| SessionWatch::register(&manager, wake).ok());
                outputs.entries.insert(
                    id.clone(),
                    Endpoint {
                        name,
                        manager,
                        volume,
                        _watch: watch,
                    },
                );
            }
            let endpoint = &outputs.entries[&id];
            if Self::refresh_endpoint(&id, endpoint, sessions, &mut present, ledger).is_err() {
                failed.insert(id);
            }
        }
        outputs
            .entries
            .retain(|id, _| connected.contains(id) && !failed.contains(id));
        sessions.retain(|key, session| {
            // A failed enumeration does not prove that a previously owned session disappeared.
            if failed.contains(&*session.endpoint) {
                session.present = false;
                return true;
            }
            session.present = present.contains(key);
            session.present || !session.release(ledger)
        });
        if outputs.entries.is_empty() {
            bail!("Esperando una salida de audio de Windows.");
        }
        Ok(())
    }

    fn refresh_endpoint(
        id: &str,
        endpoint: &Endpoint,
        sessions: &mut HashMap<String, Session>,
        present: &mut HashSet<String>,
        ledger: &mut Ledger,
    ) -> Result<()> {
        let enumerator = unsafe { endpoint.manager.GetSessionEnumerator()? };
        for index in 0..unsafe { enumerator.GetCount()? } {
            let Some((key, control)) = (|| -> Option<_> {
                let control = unsafe { enumerator.GetSession(index).ok()? }
                    .cast::<IAudioSessionControl2>()
                    .ok()?;
                if unsafe { control.GetState().ok()? } == AudioSessionStateExpired {
                    return None;
                }
                let key =
                    take_string(unsafe { control.GetSessionInstanceIdentifier().ok()? }).ok()?;
                Some((format!("{id}\n{key}"), control))
            })() else {
                continue;
            };
            if !sessions.contains_key(&key)
                && let Ok(session) = Session::attach(id, &control, ledger)
            {
                sessions.insert(key.clone(), session);
            }
            present.insert(key);
        }
        Ok(())
    }
}

pub struct Session {
    pub app: App,
    pub mix: ChannelMix,
    pub endpoint: Arc<str>,
    pub peak_db: f32,
    pub is_muted: bool,
    pub observed: f32,
    pub present: bool,
    /// Identifica la aplicación en Windows entre una sesión y la siguiente.
    id: String,
    meter: IAudioMeterInformation,
    volume: ISimpleAudioVolume,
    baseline: f32,
    loud_at: Option<Instant>,
    next_sample: Option<Instant>,
    controls_at: Option<Instant>,
    volume_at: Option<Instant>,
    moved_until: Option<Instant>,
    last_written: Option<f32>,
    /// El registro guarda el volumen original de esta sesión.
    held: bool,
    /// Silenciada por KAudio mientras otra aplicación suena sola.
    pub hushed: bool,
}

impl Session {
    fn attach(
        endpoint: &str,
        control: &IAudioSessionControl2,
        ledger: &mut Ledger,
    ) -> Result<Self> {
        let pid = unsafe { control.GetProcessId()? };
        if pid == 0 || pid == std::process::id() {
            bail!("Sesión fuera de la mezcla.");
        }
        let id = unsafe { control.GetSessionIdentifier() }
            .map_err(anyhow::Error::from)
            .and_then(take_string)
            .unwrap_or_default();
        let app = apps::identify(pid, Some(&id));
        let volume: ISimpleAudioVolume = control.cast()?;
        let observed = unsafe { volume.GetMasterVolume()? };
        // Windows aplica a la sesión nueva el último volumen guardado. Si lo dejó KAudio,
        // el original es el del registro y no el que se lee ahora.
        let original = ledger
            .original(&id)
            .filter(|original| observed < original - VOLUME_EPSILON);
        let mut mix = ChannelMix::default();
        if let Some(original) = original {
            mix.resume(db(observed / original));
            ledger.join(&id);
        } else {
            ledger.discard_unused(&id);
        }
        Ok(Self {
            app,
            id,
            meter: control.cast()?,
            volume,
            baseline: original.unwrap_or(observed),
            loud_at: None,
            next_sample: None,
            controls_at: None,
            volume_at: None,
            moved_until: None,
            last_written: original.map(|_| observed),
            held: original.is_some(),
            hushed: false,
            mix,
            endpoint: endpoint.into(),
            peak_db: SILENCE_DB,
            is_muted: false,
            observed,
            present: true,
        })
    }

    pub fn sample(&mut self, now: Instant, visible: bool) {
        if self.next_sample.is_some_and(|next| now < next) {
            return;
        }
        let peak = unsafe { self.meter.GetPeakValue() }
            .ok()
            .filter(|value| value.is_finite())
            .unwrap_or_default()
            .clamp(0.0, 1.0);
        self.peak_db = db(peak);
        if self.peak_db > -90.0 {
            self.loud_at = Some(now);
        }
        let quiet = !self.active(now);
        self.next_sample = quiet.then(|| now + QUIET_INTERVAL);
        let interval = match (visible, quiet) {
            (true, false) => 250,
            (true, true) | (false, false) => 1000,
            (false, true) => 3000,
        };
        if self
            .controls_at
            .is_none_or(|sample| now.duration_since(sample) >= Duration::from_millis(interval))
        {
            self.controls_at = Some(now);
            self.is_muted = unsafe { self.volume.GetMute() }.is_ok_and(|value| value.as_bool());
            if !self.refresh_volume(now) {
                self.peak_db = SILENCE_DB;
            }
        }
    }

    /// Ha sonado hace poco.
    pub fn active(&self, now: Instant) -> bool {
        self.loud_at
            .is_some_and(|at| now.duration_since(at) < QUIET_AFTER)
    }

    fn refresh_volume(&mut self, now: Instant) -> bool {
        let Ok(volume) = (unsafe { self.volume.GetMasterVolume() }) else {
            return false;
        };
        self.volume_at = Some(now);
        if (self.observed - volume).abs() >= VOLUME_EPSILON {
            // Lo ha movido Windows o la propia aplicación: los reproductores ponen el suyo al
            // abrir cada vídeo. Es el nuevo punto de partida y la nivelación sigue. Solo el
            // control de KAudio la quita.
            self.baseline = volume;
            self.last_written = None;
            self.moved_until = Some(now + EXTERNAL_PAUSE);
        }
        self.observed = volume;
        true
    }

    pub fn is(&self, name: &str) -> bool {
        self.app.exe.eq_ignore_ascii_case(name)
    }

    pub fn baseline(&self) -> f32 {
        self.baseline
    }

    /// Volumen de partida de la nivelación: el de la persona sin pasar del tope.
    pub fn base(&self, cap: Option<f32>) -> f32 {
        self.baseline.min(cap.unwrap_or(1.0))
    }

    /// Cambia el volumen que ha elegido la persona y conserva la reducción que hubiera.
    pub fn set_volume(&mut self, volume: f32, cap: Option<f32>, ledger: &mut Ledger) {
        let volume = volume.clamp(0.0, 1.0);
        let base = self.base(cap);
        let reduction = if self.last_written.is_some() && base > VOLUME_EPSILON {
            (self.observed / base).min(1.0)
        } else {
            1.0
        };
        let desired = volume.min(cap.unwrap_or(1.0)) * reduction;
        let reduced = desired < volume - VOLUME_EPSILON;
        if reduced {
            self.hold(volume, ledger);
        }
        if unsafe { self.volume.SetMasterVolume(desired, &EVENT_CONTEXT) }.is_err() {
            return;
        }
        self.baseline = volume;
        self.observed = desired;
        self.moved_until = None;
        self.last_written = reduced.then_some(desired);
        if !reduced {
            self.forget(ledger);
        }
    }

    pub fn set_muted(&mut self, muted: bool, silenced: &mut Ledger) {
        if unsafe { self.volume.SetMute(muted, &EVENT_CONTEXT) }.is_ok() {
            self.is_muted = muted;
            self.hushed = false;
            silenced.clear(&self.id);
        }
    }

    /// Silencia la sesión mientras otra aplicación suena sola. Si ya lo estaba, no la toca.
    pub fn hush(&mut self, silenced: &mut Ledger) {
        if self.hushed || unsafe { self.volume.GetMute() }.map_or(true, |value| value.as_bool()) {
            return;
        }
        // Windows recuerda el silencio entre sesiones: se anota antes por si KAudio se cierra.
        silenced.hold(&self.id, 1.0);
        silenced.flush();
        if unsafe { self.volume.SetMute(true, &EVENT_CONTEXT) }.is_ok() {
            self.hushed = true;
            self.is_muted = true;
        }
    }

    /// Reconoce un silencio que KAudio dejó puesto en una sesión anterior.
    pub fn adopt_hush(&mut self, silenced: &Ledger) {
        self.hushed |= silenced.original(&self.id).is_some()
            && unsafe { self.volume.GetMute() }.is_ok_and(|value| value.as_bool());
    }

    fn needs_write(&self, desired: f32, cap: Option<f32>) -> bool {
        let difference = (self.observed - desired).abs();
        difference >= VOLUME_EPSILON
            && (cap.is_some_and(|cap| self.observed > cap + VOLUME_EPSILON)
                || (self.observed.min(desired) < self.observed.max(desired) * 0.98628)
                || self.last_written.is_some() && (self.baseline - desired).abs() < VOLUME_EPSILON)
    }

    pub fn apply(&mut self, gain: Gain, cap: Option<f32>, now: Instant, ledger: &mut Ledger) {
        if self.held && self.last_written.is_none() {
            self.forget(ledger);
        }
        let desired = gain.target(self.base(cap));
        if self.is_muted
            || self.moved_until.is_some_and(|until| until > now)
            || !self.needs_write(desired, cap)
        {
            return;
        }
        // Confirm the live slider before writing so a cached value never overwrites an outside change.
        if self.volume_at != Some(now) && !self.refresh_volume(now) {
            return;
        }
        if self.moved_until.is_some_and(|until| until > now) {
            return;
        }
        // El original se registra antes de tocar el volumen.
        self.hold(self.baseline, ledger);
        if unsafe { self.volume.SetMasterVolume(desired, &EVENT_CONTEXT) }.is_ok() {
            self.last_written = Some(desired);
            self.observed = desired;
            if (self.baseline - desired).abs() < VOLUME_EPSILON {
                self.forget(ledger);
            }
        }
    }

    fn hold(&mut self, original: f32, ledger: &mut Ledger) {
        if !self.held {
            ledger.join(&self.id);
            self.held = true;
        }
        ledger.hold(&self.id, original);
    }

    fn forget(&mut self, ledger: &mut Ledger) {
        if std::mem::take(&mut self.held) {
            ledger.finish(&self.id);
        }
    }

    pub fn relinquish(&mut self, ledger: &mut Ledger) {
        self.forget(ledger);
        self.last_written = None;
        self.baseline = self.observed;
    }

    pub fn release(&mut self, ledger: &mut Ledger) -> bool {
        let Some(last) = self.last_written else {
            // La persona ya había elegido otro volumen: el original anotado no sirve.
            self.forget(ledger);
            return true;
        };
        let Ok(current) = (unsafe { self.volume.GetMasterVolume() }) else {
            // La sesión ya no existe. El registro conserva el original para la siguiente.
            if std::mem::take(&mut self.held) {
                ledger.leave(&self.id);
            }
            self.last_written = None;
            return true;
        };
        if (last - current).abs() >= VOLUME_EPSILON {
            self.baseline = current;
            self.observed = current;
        } else if unsafe { self.volume.SetMasterVolume(self.baseline, &EVENT_CONTEXT) }.is_ok() {
            self.observed = self.baseline;
        } else {
            return false;
        }
        self.forget(ledger);
        self.last_written = None;
        true
    }
}
