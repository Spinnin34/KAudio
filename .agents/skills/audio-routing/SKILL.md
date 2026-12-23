---
name: audio-routing
description: Diseña selección de dispositivos, sesiones, rutas, mezcla de canales y recuperación ante cambios o fallos de audio.
---

# Audio routing

Usa esta skill al conectar aplicaciones, dispositivos de captura, salidas, mezcladores o rutas virtuales.

## Modelo de ruta

Identifica por separado aplicación, sesión, flujo, dispositivo lógico, dispositivo físico y endpoint predeterminado. Una sesión puede contener varios flujos y, en algunas configuraciones Windows, más de un proceso; atribuirla a un ejecutable puede ser aproximado.

Guarda IDs estables de dispositivos. Usa el nombre legible solo para mostrarlo y resuelve nombres ambiguos sin elegir silenciosamente. Define que significa predeterminado y que ocurre si cambia.

No supongas que controlar una sesión captura o procesa sus muestras. WASAPI shared mode permite controlar sesiones; los flujos exclusivos quedan fuera. Separa el mezclador por sesión de una ruta de captura-procesamiento-reproducción.

## Volumen y canales

Documenta si un control afecta a sesión, flujo, canal o endpoint. ISimpleAudioVolume aplica una ganancia uniforme a los canales de una sesión. Si se ofrece balance izquierda/derecha, usa un control por canal o una matriz de mezcla; no simules balance con un slider global.

Evita escribir volumen global del sistema para una función por aplicación. Si un límite de salida solo atenúa, conserva el nivel actual cuando se desactive y comunica que dispositivo controla.

Detecta conexión, desconexión, cambio de predeterminado e invalidación de stream. Libera handles antiguos, reenumera y recupera con política acotada y visible. Mantén identificables las sesiones que siguen bajo control.
