---
name: audio-device-integration
description: Integra dispositivos y sesiones con APIs nativas de Windows, Linux y macOS y sus modelos de permisos y hotplug.
---

# Audio device integration

Usa esta skill al enumerar, abrir, vigilar o recuperar dispositivos de audio.

## Capas por plataforma

Define una interfaz de backend que represente capacidades reales: enumeración, captura, reproducción, sesiones, volumen, canales, notificaciones y formatos. No finjas que todas las plataformas implementan control por aplicación. Aísla dependencias y código por target; una API nueva no vuelve multiplataforma al resto de la aplicación.

Investiga documentación oficial vigente y comprueba versión del sistema, permisos, arquitectura y redistribución antes de implementar una API.

- Windows: MMDevice y WASAPI para endpoints, shared/exclusive mode, captura loopback y render; Audio Sessions para volumen por sesión. Usa notificaciones para cambios de endpoint y considera MMCSS en workers sensibles al tiempo. WASAPI loopback requiere endpoint de render en shared mode.
- Linux: integra con el servidor de audio disponible. PipeWire ofrece streams y filtros en un grafo; trata PulseAudio como protocolo/servidor de compatibilidad cuando corresponda. Usa ALSA PCM directamente si se necesita ese nivel y maneja XRUN y recuperación.
- macOS: Core Audio/HAL permite enumerar y controlar hardware y propiedades; Audio Units y AVAudioEngine sirven para flujos de captura, procesamiento y reproducción. Core Audio taps pueden capturar audio de procesos en versiones compatibles; confirma permisos y requisitos del sistema.

Al reconectar, vuelve a consultar formato, canales, período y reloj. No reutilices buffers ni IDs de una instancia invalidada.

## Documentación primaria

- [Microsoft WASAPI loopback](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording)
- [Microsoft Audio Sessions](https://learn.microsoft.com/en-us/windows/win32/coreaudio/session-volume-controls)
- [Microsoft MMCSS](https://learn.microsoft.com/en-us/windows/win32/procthread/multimedia-class-scheduler-service)
- [PipeWire API](https://docs.pipewire.org/page_api.html)
- [ALSA PCM API](https://www.alsa-project.org/alsa-doc/alsa-lib/pcm.html)
- [Apple Core Audio](https://developer.apple.com/documentation/coreaudio/)
- [Apple AVAudioEngine](https://developer.apple.com/documentation/avfaudio/audio-engine)
