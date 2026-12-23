
# KAudio

Mezclador por aplicación para Windows 10 y 11. Detecta sesiones en las salidas activas, nivela diferencias gradualmente y conserva las prioridades que eliges para cada aplicación.

![Mezcla de KAudio: Spotify baja mientras suena Discord](docs/screenshots/mezcla.png)

*Capturas de la interfaz de KAudio con aplicaciones de ejemplo.*

## Instalación en Windows

Descarga **KAudio-0.8.0-Setup-x64.exe** desde [Releases](https://github.com/Spinnin34/KAudio/releases/latest) y ábrelo. El instalador crea un acceso en Inicio para tu cuenta y agrega KAudio a **Configuración → Aplicaciones instaladas**. Los perfiles y ajustes se guardan en %APPDATA%\KAudio. La instalación y la desinstalación conservan esos archivos.

## Primeros pasos

1. Si tienes otra versión de KAudio abierta, sal de ella desde la bandeja. Abre **kaudio-gui.exe**.
2. Elige un modo y pulsa el botón de encendido. En **Aplicaciones**, deja cada una en **Auto** o márcala como **Primero**, **Normal** o **Fondo**. Apaga su interruptor para devolverle el control de su volumen.
3. Cierra la ventana para dejar KAudio en la bandeja. Se liberan los recursos de dibujo de la GPU y la medición de audio mantiene el intervalo configurado. El icono abre la mezcla y el menú permite detenerla o salir. Con la restauración activada, KAudio devuelve los volúmenes de las sesiones que aún controla.

En **Ajustes → Ventana** puedes activar el inicio con Windows. KAudio se abrirá en la bandeja y empezará a nivelar. **Empezar a nivelar al abrir KAudio** hace lo mismo cuando lo abres tú, sin pulsar el encendido. Solo una instancia de KAudio puede controlar los volúmenes.

## Modos de mezcla

| Modo | Comportamiento |
| --- | --- |
| Equilibrado | Corrige con suavidad los cambios que se mantienen. |
| Varias fuentes | Resuelve solapamientos y hace espacio entre fuentes de nivel parecido. |
| Conversaciones | Da prioridad a las aplicaciones de llamadas conocidas y baja los reproductores de música habituales. |
| Juego | Da prioridad al chat y acorta la reacción del nivelador. |
| Cine | Conserva más dinámica mediante correcciones graduales. |
| Escucha suave | Reduce picos detectados y limita la salida principal de Windows al 35 %. |
| Solo prioridades | Mantiene el nivel base y hace sitio a las apps de mayor prioridad. La reducción de picos se puede ajustar por separado. |
| Personalizado | Usa los valores que hayas guardado. |

Las prioridades manuales sobreviven al cambio de modo. Elige **Auto** en una aplicación para recuperar la asignación automática. Cuando una aplicación **Primero** tiene señal, ceden **Normal** y **Fondo**. Si la prioridad audible más alta es **Normal**, solo cede **Fondo**. Varias aplicaciones con la misma prioridad pueden sonar juntas. El motor confirma la actividad de cada aplicación antes de bajar el fondo y mantiene la reducción durante pausas breves. Las prioridades se calculan por separado para cada dispositivo de salida. Si una fuente de fondo ya suena más baja, conserva su volumen. El ajuste para varias fuentes usa una estimación basada en picos de las aplicaciones que coinciden y aplica una corrección moderada a las de niveles parecidos.

**Ajustes → Prioridad** ofrece ajustes de sensibilidad, confirmación, atenuación y recuperación. **Automatizar vídeo y voz** activa la pausa o atenuación de música según la reproducción multimedia de Windows y la señal de las apps de voz. La bajada por prioridad se suma a la nivelación, así que el fondo cede aunque ya estuviera nivelado. Entre la nivelación, los picos y el control de varias fuentes prevalece la corrección más fuerte. La nivelación reduce como máximo de 8 a 12 dB según el modo y 18 dB en Escucha suave; se cambia en **Ajustes → Niveles**. **Cuánto baja el fondo**, en la mezcla, fija la bajada por prioridad: hasta 8, 12 o 18 dB.

![Ajustes de prioridad](docs/screenshots/ajustes-prioridad.png)

## Controles de cada aplicación

Pulsa una columna para abrir su panel.

- **Tu volumen**: muévelo con el control del panel. Con la nivelación activa pasa a ser un volumen manual: KAudio deja de nivelar la aplicación, pero esta sigue cediendo a las de mayor prioridad. Se recuerda al pausar y si la aplicación reabre su audio, hasta que sales de KAudio.
- **Poner un tope**: arrastra dentro de la columna, o usa el control del panel. El líquido que queda por encima del tope se ve gris; arrastrar hasta arriba del todo lo quita. Es el volumen máximo de Windows para esa aplicación mientras KAudio nivela, aunque la subas desde Windows. También vale si no se nivela. Se guarda con los ajustes y los perfiles.
- **Silenciar** y **Oír solo esta**: la segunda calla las demás aplicaciones hasta que la quitas, se cierra la aplicación elegida o sales de KAudio.

![Tope de volumen en la columna de un juego](docs/screenshots/tope.png)

## Atajos de teclado

Se activan en **Ajustes → Ventana** y funcionan con cualquier ventana delante. Si otra aplicación ya usa una combinación, KAudio lo avisa y el resto sigue funcionando.

| Atajo | Acción |
| --- | --- |
| Ctrl + Alt + Mayús + K | Inicia o pausa la nivelación. |
| Ctrl + Alt + Mayús + M | Silencia la aplicación que tienes delante o le devuelve el sonido. |
| Ctrl + Alt + Mayús + O | Deja sonar solo esa aplicación. Otra pulsación devuelve el sonido a todas. |
| Ctrl + Alt + Mayús + Re Pág / Av Pág | Sube o baja su volumen un 5 %. |

Con la ventana de KAudio delante, valen para la aplicación abierta en el panel.

## Perfiles automáticos

En **Ajustes → Perfiles**, elige un perfil y añade una aplicación en **Cargarlo con una aplicación**. KAudio lo carga cuando esa aplicación abre su audio. Unos segundos después de cerrarla vuelve a los ajustes que tenías, también si KAudio se cerró a mitad. Los cambios que hagas mientras tanto se pierden al volver, salvo que actualices el perfil. Si cargas otro perfil a mano, se queda el que elijas.

![Perfil que se carga al abrir un juego](docs/screenshots/ajustes-perfiles.png)

## Juegos y estabilidad del volumen

Windows cambia el volumen de una aplicación después de que suene un golpe, así que perseguir cada pico solo baja el sonido siguiente. KAudio aprende el nivel habitual de cada aplicación y mantiene un ajuste estable:

- Un golpe suelto, un silencio o una calma de menos de 12 segundos no mueven el volumen.
- **Proteger juegos** detecta los juegos por su carpeta, su motor o su nombre. En **Auto** no bajan por otras aplicaciones y su nivelación se limita a 8 dB. Si les asignas una prioridad, se aplica la que elijas.
- Solo **Tu volumen**, dentro de KAudio, o sus atajos quitan la nivelación de una aplicación. **Volver a nivelar** la devuelve. Si el volumen cambia desde Windows o lo mueve la propia aplicación, como hacen algunos reproductores al abrir un vídeo, KAudio lo toma como punto de partida y sigue nivelando.
- `%APPDATA%\KAudio\icons` guarda los iconos ya leídos. Se renuevan al actualizarse cada aplicación y se puede borrar sin perder ajustes.
- `%APPDATA%\KAudio\volumes.json` guarda los volúmenes originales mientras están reducidos. Un cierre inesperado o una sesión nueva del juego ya no acumulan reducciones.
- Windows baja por su cuenta los demás sonidos durante las llamadas. KAudio avisa si ese ajuste está activo y permite quitarlo.

**Simular ajustes** muestra las correcciones previstas sin escribir volúmenes. En **Ajustes → Perfiles** puedes guardar, duplicar, cargar, actualizar, renombrar y borrar los ajustes de la mezcla, incluidas las prioridades manuales. Los ajustes de **Ventana** son comunes a todos los perfiles. KAudio guarda los archivos en %APPDATA%\KAudio y puede leer los archivos de AutoLevel si faltan.

## Escucha

- **Detectar sonido sostenido** pondera la continuidad de los picos muestreados. Puede detectar una señal continua con picos moderados, mientras los huecos reducen el peso de avisos y transitorios. Se puede ajustar en **Ajustes → Niveles**. Es una estimación de la envolvente, con unidades relativas a la señal digital.

- **Reducir picos** baja poco a poco las aplicaciones que superan el techo una y otra vez. No es un limitador: el sondeo puede perder transitorios breves y las señales se pueden sumar al mezclarse.
- **Limitar salida de Windows** reduce el volumen de la salida principal, o de la salida física elegida al procesar audio, hasta el máximo elegido en **Ajustes → Escucha**. Quitar el límite o salir de KAudio conserva el volumen de salida actual.
- El porcentaje de Windows y los picos digitales en dBFS no indican el nivel sonoro en el oído. Medir exposición requiere calibración. [Estándar OMS–UIT](https://www.who.int/publications/i/item/9789241515276)


## Salida procesada y prueba de escucha

El botón con el nombre de la salida, arriba a la derecha, permite escoger el dispositivo de origen donde Windows mezcla el audio de las aplicaciones y hasta dos salidas físicas de destino. Asigna las aplicaciones al origen desde el mezclador de Windows. KAudio captura su mezcla compartida y envía la misma señal procesada a ambas salidas; deja **Salida 2** en «Ninguna» para usar solo una. Las aplicaciones enviadas a otros dispositivos no se incluyen en esa captura. El instalador 0.8.0 incluye la aplicación; el dispositivo virtual propio sigue necesitando completar la firma de Microsoft antes de incluirse en un instalador público.

Con la ruta activada, el panel **Salida procesada** muestra la sonoridad momentánea, la sonoridad a tres segundos y el pico verdadero antes y después del procesado. El ajuste de sonoridad solo atenúa, y el ajuste inicial de ganancia es 0 dB. La comparación mantiene el limitador. Las aplicaciones enviadas a otro dispositivo quedan fuera de esta medición. Para escuchar un ejemplo en el destino seleccionado, usa **Prueba de voz y música**.

Puedes conservar la ruta al pausar la nivelación si eliges un dispositivo de destino concreto. Si desaparece, KAudio vuelve a intentar abrirlo. Al salir por completo se detiene el encaminamiento. Desde el menú de la bandeja puedes abrir **Seleccionar salida en Windows** para volver a tus altavoces. El idioma y el diagnóstico local se encuentran en **Ajustes → Ventana**. El diagnóstico incluye mediciones digitales, recuentos y estado del motor.

![Ajustes de la salida procesada](docs/screenshots/ajustes-salida.png)

## Consola

    kaudio.exe list
    kaudio.exe monitor
    kaudio.exe run --dry-run --mode calls --foreground discord.exe --background spotify.exe
    kaudio.exe --profile Gaming run
    kaudio.exe run --boost --boost-source "KAudio" --boost-output "Altavoces" --boost-output-2 "Auriculares"
    kaudio.exe media
    kaudio.exe profiles --help
    kaudio.exe startup --help
    kaudio.exe config --help

**Ctrl+C** detiene la nivelación de consola y restaura las sesiones si está habilitada la restauración.

## Compilar

Requiere Rust 1.92 o posterior, Windows MSVC y el SDK de Windows.

    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked
    .\build.ps1 -Destination dist/KAudio-0.8.0
    .\installer\build-msi.ps1 -WixBin C:\ruta\a\WiX\bin
    .\installer\build-setup.ps1 -WixBin C:\ruta\a\WiX\bin

El instalador se compila con [WiX 3.14.1](https://github.com/wixtoolset/wix3/releases/tag/wix3141rtm).

KAudio implementa en Rust funciones del proyecto [AutoLevel](https://github.com/code-nite/autolevel).


### Controlador virtual para Windows 11 x64

`driver/build-driver.ps1` compila el dispositivo WaveRT estéreo a partir de la revisión fijada de Microsoft y genera el SYS, el INF y su catálogo. Requiere Visual Studio con herramientas C++, WDK y SDK de Windows. `installer/build-setup.ps1 -WixBin <ruta> -DriverFiles <carpeta>` comprueba el catálogo firmado antes de incluir el controlador en el mismo setup. La rama de instalación del controlador requiere validación en equipos de prueba con los binarios firmados.

### Verificación del motor

`cargo test --locked --release` ejecuta las regresiones de mezcla, migración y procesado estéreo. El ejemplo `check_master` lee estéreo f32le y escribe la salida alineada para compararla con herramientas externas. Admite 44100 y 48000 Hz. Por ejemplo, `cargo run --release --example check_master -- input.f32 output.f32 --rate 48000 --ceiling -3 --target -23`.

`cargo run --release --example pumping` mide cuánto se mueve el volumen en escenas simuladas. `cargo run --release --example live_check -- "<salida>"` prueba el motor con sesiones reales de Windows y un tono casi inaudible. `cargo run --release --example ui_preview -- <carpeta>` guarda capturas de la interfaz. Para iterar, `--profile fast` compila más deprisa.
