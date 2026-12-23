---
name: realtime-audio
description: Protege callbacks y workers de audio sensibles al tiempo frente a bloqueos, asignaciones, carga variable, underruns y deriva de reloj.
---

# Realtime audio

Usa esta skill cuando el audio debe procesarse dentro de plazos de captura o reproducción.

## Clasifica la ruta

Distingue callback de dispositivo, worker despertado por evento y loop de sondeo. Un stream shared con eventos no es automáticamente hard real-time. Mide deadlines y latencia de extremo a extremo en el sistema soportado.

## Hilo de audio

En callbacks o secciones con plazo estricto:

- No hagas E/S de archivos o red, logging síncrono, asignación/liberación dinámica ni trabajo de UI.
- No uses mutexes bloqueantes ni esperes otra tarea. Usa datos inmutables, atomics o colas acotadas con política explícita al llenarse.
- No hagas operaciones COM que puedan bloquear. Resuelve dispositivos y parámetros en el hilo de control y envía comandos compactos.
- Mantén buffers y estado DSP preasignados. Limita el trabajo por frame y bloque.

En workers WASAPI sensibles al tiempo, registra MMCSS cuando corresponda y libera el registro con RAII. Si el registro falla, continúa con comportamiento seguro y diagnóstico. MMCSS no sustituye un diseño sin bloqueos.

## Buffers y relojes

Define que hacer ante underrun, overrun, discontinuidad y cola llena: descartar audio, insertar silencio o reiniciar. No ocultes sucesos distintos en un contador. Compara relojes de captura y reproducción y corrige deriva gradualmente y con límites.

Expone frames procesados, cola máxima, underruns, discontinuidades, reconexiones y tiempo de procesamiento sin bloquear el hilo. Revisa carga alta y desconexión de dispositivos.
