//! Avisos de Windows cuando aparece una sesión de audio o cambia un dispositivo.
//! Sustituyen a la enumeración continua de todas las salidas.
use std::sync::mpsc::Sender;

use windows::Win32::{
    Foundation::PROPERTYKEY,
    Media::Audio::{
        DEVICE_STATE, EDataFlow, ERole, IAudioSessionControl, IAudioSessionManager2,
        IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDeviceEnumerator,
        IMMNotificationClient, IMMNotificationClient_Impl,
    },
};
use windows_core::{PCWSTR, Ref, Result, implement};

use crate::engine::Command;

// Los avisos llegan en hilos de Windows que no pueden bloquearse: solo envían un mensaje.
#[implement(IAudioSessionNotification)]
struct SessionEvents(Sender<Command>);

impl IAudioSessionNotification_Impl for SessionEvents_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        let _ = self.0.send(Command::Refresh);
        Ok(())
    }
}

pub struct SessionWatch {
    manager: IAudioSessionManager2,
    events: IAudioSessionNotification,
}

impl SessionWatch {
    pub fn register(manager: &IAudioSessionManager2, wake: Sender<Command>) -> Result<Self> {
        let events: IAudioSessionNotification = SessionEvents(wake).into();
        unsafe { manager.RegisterSessionNotification(&events)? };
        Ok(Self {
            manager: manager.clone(),
            events,
        })
    }
}

impl Drop for SessionWatch {
    fn drop(&mut self) {
        let _ = unsafe { self.manager.UnregisterSessionNotification(&self.events) };
    }
}

#[implement(IMMNotificationClient)]
struct DeviceEvents(Sender<Command>);

impl IMMNotificationClient_Impl for DeviceEvents_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(Command::Refresh);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Command::Refresh);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Command::Refresh);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Command::Refresh);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

pub struct DeviceWatch {
    devices: IMMDeviceEnumerator,
    events: IMMNotificationClient,
}

impl DeviceWatch {
    pub fn register(devices: &IMMDeviceEnumerator, wake: Sender<Command>) -> Result<Self> {
        let events: IMMNotificationClient = DeviceEvents(wake).into();
        unsafe { devices.RegisterEndpointNotificationCallback(&events)? };
        Ok(Self {
            devices: devices.clone(),
            events,
        })
    }
}

impl Drop for DeviceWatch {
    fn drop(&mut self) {
        let _ = unsafe {
            self.devices
                .UnregisterEndpointNotificationCallback(&self.events)
        };
    }
}
