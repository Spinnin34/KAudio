---
name: audio-engineering
description: Aplica criterios de ingeniería de audio a rutas de señal, niveles, formatos, ganancia, headroom, latencia y calidad.
---

# Audio engineering

Usa esta skill cuando una decisión afecte a la señal, a lo que se oye o a cómo se mide.

## Ruta, formato y niveles

Traza la ruta desde la fuente hasta la salida e indica dónde se mide, convierte, mezcla, atenúa y limita. Distingue aplicación, sesión, flujo, dispositivo lógico y salida física.

Verifica frecuencia de muestreo, profundidad y representación de muestras, orden de canales, intercalado y formatos aceptados. Al convertir, identifica quién remuestrea y qué calidad o latencia añade.

Etiqueta cada medida: dBFS para amplitud digital, dBTP para pico verdadero, LUFS para sonoridad con método y ventana definidos, y dB SPL solo con transductor y ruta calibrados. El porcentaje de un control del sistema no es dB SPL; no deduzcas nivel en el oído ni dosis auditiva sin calibración.

Reserva headroom antes de sumar fuentes o añadir ganancia. Explica si un techo protege picos de muestra o verdaderos. Limitar después del clipping no recupera la señal recortada. Distingue ruido de cuantización, ruido de fondo y distorsión.

## Tiempo

Calcula latencia por etapas: período de captura, colas, bloques DSP, lookahead, buffer de salida y dispositivo. El tamaño de bloque no equivale a latencia total. Distingue latencia, jitter y discontinuidades/underruns.

Al revisar un nivelador, comprueba el punto del medidor respecto a la ganancia que controla. Mide con señal estable y varios valores de volumen para detectar realimentación.
