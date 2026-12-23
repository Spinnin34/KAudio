---
name: audio-quality
description: Evalúa nivel, sonoridad, picos, clipping, estéreo y artefactos comparando audio original y procesado.
---

# Audio quality

Usa esta skill al medir calidad, uniformidad de sonoridad o protección de picos.

## Mide la propiedad correcta

- Peak de muestra y RMS se expresan respecto a la escala digital y dependen de la ventana.
- LUFS depende del método de sonoridad y su ventana (momentary, short-term, integrated).
- True peak estima picos intersample; registra filtro y tolerancia del medidor.
- dB SPL requiere calibración electroacústica. No derives seguridad de escucha de dBFS, LUFS o porcentaje del mezclador.

Etiqueta medidores, techo, hold y ventana. Separa nivel de entrada, volumen de sesión, ganancia aplicada y salida medida.

## Artefactos y estéreo

Comprueba clipping, distorsión, ruido, bombeo, respiración de puerta, clicks en cambios, pérdida de transitorios y latencia. En estéreo inspecciona ambos canales, polaridad, balance, correlación y compatibilidad mono. Un peak combinado no detecta por sí solo un canal invertido.

Compara original y procesado con igual sample rate, alineación temporal y ganancia de escucha igualada. Mide el retardo antes de usar null tests. Incluye silencio, tonos, transitorios, señales densas y material real.

Verifica techos true peak con medición independiente en cada formato y sample rate admitidos. Informa tolerancia, lookahead y diferencias entre medidores; una gráfica no prueba ausencia de clipping.
