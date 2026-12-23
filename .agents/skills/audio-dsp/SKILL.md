---
name: audio-dsp
description: Diseña y revisa filtros, ecualizacion, mezcla, dinámica, limitacion, suavizado y medición de audio digital.
---

# Audio DSP

Usa esta skill al procesar señales por muestras o bloques.

## Elegir y configurar el DSP

- Elige FIR si la respuesta de fase/linealidad lo exige y el coste y retardo son aceptables. Elige IIR si se necesitan etapas compactas y baja latencia. Comprueba estabilidad y respuesta en cada sample rate admitido.
- En EQ paramétrica, documenta frecuencia, ganancia y Q. Convierte coeficientes al cambiar de sample rate y suaviza sus cambios para evitar saltos. Paso alto, paso bajo y shelving también modifican fase y headroom.
- En compresores y puertas, especifica detector (pico o RMS), umbral, ratio, rodilla, ataque, release, hold, sidechain y compensación de ganancia.
- Un limitador true peak necesita anticipación y detección intersample adecuada. Explica lookahead y retardo. No llames limitador sample accurate a un control de volumen actualizado por sondeo.
- Define la ley de suma y headroom. Combina atenuaciones con una política determinista, sin apilarlas accidentalmente.

## Tiempo real y validación

Mantén estado DSP preasignado y de tamaño fijo. Separa cambios de control del procesamiento y suaviza parámetros en unidades claras (por ejemplo, ms). Evita recortar duramente salvo como protección final visible. Impide que NaN e infinitos contaminen el estado.

Usa tonos, barridos, impulsos, ruido, silencio, transitorios y mezclas estéreo. Comprueba magnitud, fase cuando importe, latencia, recuperación, clipping y relación entre canales con distintos tamaños de bloque. Compara true peak y LUFS con un medidor independiente cuando se afirmen esos valores.
