use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    Spanish,
    English,
}

impl Language {
    pub fn activate(self) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        ENGLISH.store(
            match self {
                Self::Spanish => false,
                Self::English => true,
                Self::System => (unsafe { GetUserDefaultUILanguage() } & 0x3ff) != 0x0a,
            },
            Ordering::Relaxed,
        );
    }
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}
pub fn tr(es: &'static str) -> &'static str {
    if !english() {
        return es;
    }
    match es {
        "Tus aplicaciones suenan con su volumen original." => {
            "Your apps are playing at their original volume."
        }
        "Cambiar salida" => "Change output",
        "Simulando" => "Simulating",
        "Nivelando" => "Leveling",
        "Reproduce algo y aparecerá aquí" => "Play something and it will show up here",
        "Pulsa el botón rojo y KAudio equilibrará tus aplicaciones." => {
            "Press the red button and KAudio will balance your apps."
        }
        "sin señal" => "no signal",
        "Tu volumen" => "Your volume",
        "Arrastra arriba o abajo para poner un tope. Arriba del todo lo quita." => {
            "Drag up or down to set a cap. The very top removes it."
        }
        "Silenciar" => "Mute",
        "Activar sonido" => "Unmute",
        "Oír solo esta" => "Solo",
        "Oír todas" => "Hear all",
        "Silencia las demás aplicaciones hasta que lo quites o salgas de KAudio." => {
            "Mutes the other apps until you turn it off or quit KAudio."
        }
        "Poner un tope" => "Set a volume cap",
        "Volumen máximo" => "Maximum volume",
        "Con KAudio en marcha, esta aplicación nunca pasa de este volumen de Windows." => {
            "While KAudio is on, this app never goes above this Windows volume."
        }
        "Callada por ahora" => "Muted by solo",
        "En su tope" => "At its cap",
        "Cuánto baja el fondo" => "How much the background drops",
        "Poco" => "A little",
        "Bastante" => "Medium",
        "Mucho" => "A lot",
        "Hasta 8 dB: el fondo sigue presente." => "Up to 8 dB: the background stays present.",
        "Hasta 12 dB: la primera se entiende con claridad." => {
            "Up to 12 dB: the first app comes through clearly."
        }
        "Hasta 18 dB: el fondo casi desaparece." => {
            "Up to 18 dB: the background almost disappears."
        }
        "Volumen manual" => "Manual volume",
        "Silenciada" => "Muted",
        "En pausa" => "Paused",
        "Señal" => "Signal",
        "Nivelar esta aplicación" => "Level this app",
        "Ajuste de KAudio" => "KAudio adjustment",
        "Mezclador de Windows" => "Windows mixer",
        "Cada aplicación con sonido tiene su propia columna." => {
            "Every app with sound gets its own column."
        }
        "Todo en silencio" => "All quiet",
        "Volumen en Windows" => "Windows volume",
        "Abrir KAudio" => "Open KAudio",
        "Abrir mezclador de Windows" => "Open Windows volume mixer",
        "Activada" => "Enabled",
        "Activar después de" => "Activate after",
        "Actualizar aplicaciones" => "Refresh applications",
        "Actualizar dispositivos" => "Refresh devices",
        "Actualizar perfil" => "Update profile",
        "Actualizar" => "Update",
        "Ajustes" => "Settings",
        "Al detectar vídeo" => "When video starts",
        "Al detectar voz" => "When voice is detected",
        "Añadir" => "Add",
        "Aplicaciones de música" => "Music apps",
        "Aplicaciones de vídeo" => "Video apps",
        "Aplicaciones de voz" => "Voice apps",
        "Aplicar prioridades por aplicación" => "Use application priorities",
        "Ataque" => "Attack",
        "Atenuación de la música" => "Music attenuation",
        "Atenuación máxima por prioridad" => "Maximum priority attenuation",
        "Automatizar vídeo y voz" => "Automate video and voice",
        "Baja si compite con audio de mayor prioridad." => {
            "Turns down when higher-priority audio competes."
        }
        "Buscando dispositivos" => "Looking for devices",
        "Cada perfil guarda los ajustes de la mezcla. Los de Ventana son comunes a todos." => {
            "Each profile saves the mix settings. Window settings are shared by all of them."
        }
        "Cargarlo con una aplicación" => "Load it with an app",
        "KAudio carga este perfil cuando la aplicación abre su audio. Al cerrarla vuelven los ajustes que tenías." => {
            "KAudio loads this profile when the app opens its audio. Your earlier settings return when it closes."
        }
        "Añadir aplicación" => "Add an app",
        "Abre una aplicación con sonido para añadirla." => "Open an app with sound to add it.",
        "Empezar a nivelar al abrir KAudio" => "Start leveling when KAudio opens",
        "Atajos de teclado globales" => "Global keyboard shortcuts",
        "Funcionan con cualquier ventana delante, también con un juego." => {
            "They work with any window in front, including games."
        }
        "Iniciar o pausar la nivelación" => "Start or pause leveling",
        "Silenciar la aplicación que tienes delante" => "Mute the app in front",
        "Oír solo la aplicación que tienes delante" => "Solo the app in front",
        "Subir su volumen" => "Turn it up",
        "Bajar su volumen" => "Turn it down",
        "Ctrl + Alt + Mayús + K" => "Ctrl + Alt + Shift + K",
        "Ctrl + Alt + Mayús + M" => "Ctrl + Alt + Shift + M",
        "Ctrl + Alt + Mayús + O" => "Ctrl + Alt + Shift + O",
        "Ctrl + Alt + Mayús + Re Pág" => "Ctrl + Alt + Shift + Page Up",
        "Ctrl + Alt + Mayús + Av Pág" => "Ctrl + Alt + Shift + Page Down",
        "Calcula el nivel y la corrección sin tocar el volumen." => {
            "Preview the level and correction without changing the volume."
        }
        "Cancelar" => "Cancel",
        "Cargar" => "Load",
        "Cede algo de espacio a Primero y tiene paso sobre Fondo." => {
            "Makes room for foreground audio and takes priority over background audio."
        }
        "Cede espacio solo cuando dos prioridades compiten." => {
            "Makes room when two priority levels compete."
        }
        "Cede prioridad" => "Ducking",
        "Cerrar aviso" => "Dismiss",
        "Cine" => "Cinema",
        "Conectando con el audio de Windows…" => "Connecting to Windows audio…",
        "Confirmar la actividad tras" => "Confirm activity after",
        "Conserva la ruta al dispositivo elegido y el limitador. Si se desconecta, KAudio esperará a que vuelva." => {
            "Keeps the selected output and limiter active. If disconnected, KAudio waits for the device to return."
        }
        "Conserva los contrastes entre las escenas." => "Preserves the contrast between scenes.",
        "Control de mezcla" => "Mix controls",
        "Conversaciones" => "Calls",
        "Corrección máxima" => "Maximum gain",
        "Correcciones suaves y reducción de picos." => "Gradual leveling and peak reduction.",
        "Corrige poco a poco los cambios que se mantienen." => {
            "Gradually corrects sustained level changes."
        }
        "Da más espacio a las llamadas y deja la música de fondo." => {
            "Makes calls stand out over background music."
        }
        "Da prioridad al chat sin bajar de golpe el juego." => {
            "Prioritizes voice chat and lowers the game gradually."
        }
        "Deja espacio entre varias apps y conserva las fuentes suaves." => {
            "Balances competing apps while preserving quieter sources."
        }
        "Detectar sonido sostenido" => "Detect sustained sound",
        "Detener nivelación" => "Stop leveling",
        "Detener simulación" => "Stop simulation",
        "Duplicar perfil" => "Duplicate profile",
        "Duplicar" => "Duplicate",
        "El límite solo baja el volumen. Al quitarlo se conserva el valor actual." => {
            "The cap only lowers the volume. Removing it preserves the current level."
        }
        "El límite se aplica a las dos salidas físicas configuradas." => {
            "The cap applies to both configured physical outputs."
        }
        "El nivel sonoro en el oído y la dosis de exposición requieren una salida calibrada." => {
            "Sound level at the ear and exposure dose require a calibrated output."
        }
        "Envía las apps a la salida de origen. KAudio captura su mezcla compartida y la reproduce en una o dos salidas físicas. La ganancia de 0 dB respeta el volumen original." => {
            "Route apps to the source output. KAudio captures its shared mix and plays it through one or two physical outputs. Gain of 0 dB preserves the original level."
        }
        "Elige un dispositivo" => "Choose a device",
        "Eliminar perfil" => "Delete profile",
        "Eliminar" => "Delete",
        "En silencio" => "Silent",
        "Entrada" => "Input",
        "Equilibrado" => "Balanced",
        "Esa aplicación ya está en la lista." => "That application is already listed.",
        "Escribe el nombre de una aplicación de voz." => "Enter a voice application name.",
        "Escucha suave" => "Gentle listening",
        "Escucha" => "Listening",
        "Estima la continuidad de la señal además de sus picos." => {
            "Estimates sustained signal levels alongside peaks."
        }
        "Excluir aplicaciones" => "Exclude applications",
        "Fondo" => "Background",
        "Frecuencia de muestreo" => "Sample rate",
        "Ganancia" => "Gain",
        "Guardar ajustes" => "Save settings",
        "Guardar perfil" => "Save profile",
        "Guardar" => "Save",
        "Hace espacio a la prioridad más alta cuando varias aplicaciones coinciden en la misma salida." => {
            "Makes room for the highest priority when multiple apps share an output."
        }
        "Hace espacio para esta aplicación cuando se solapa con otras." => {
            "Makes room for this application when it overlaps others."
        }
        "Iniciar con Windows y nivelar en segundo plano" => {
            "Start with Windows and level audio in the background"
        }
        "Iniciar con Windows" => "Start with Windows",
        "Iniciar nivelación" => "Start leveling",
        "Juego" => "Gaming",
        "KAudio · En espera" => "KAudio · Standby",
        "KAudio · Nivelación activa" => "KAudio · Leveling active",
        "KAudio · Simulación" => "KAudio · Simulation",
        "KAudio detecta voz en las aplicaciones incluidas en la mezcla." => {
            "KAudio detects speech activity in the applications included in the mix."
        }
        "La ruta de inicio cambió. Marca la casilla para actualizarla." => {
            "The startup path changed. Select the checkbox to update it."
        }
        "Lectura de señal" => "Signal polling interval",
        "Limitar salida de Windows" => "Limit Windows output",
        "Límite de reducción" => "Maximum reduction",
        "Mantener KAudio en la bandeja al cerrar la ventana" => {
            "Keep KAudio in the tray when closing the window"
        }
        "Mantener la prioridad tras silencio" => "Hold priority after silence",
        "Mantener la salida al pausar la nivelación" => {
            "Keep the output connected when leveling is paused"
        }
        "Mantener prioridad tras el silencio" => "Hold priority after silence",
        "Margen de mezcla estimado" => "Estimated mix headroom",
        "Medición inicial" => "Initial measurement",
        "Medición" => "Measurement",
        "Mezcla compartida" => "Sharing the mix",
        "Midiendo" => "Measuring",
        "Nivel objetivo" => "Target level",
        "Niveles" => "Levels",
        "Ninguna (usar una salida)" => "None (use one output)",
        "Nombre del perfil" => "Profile name",
        "Nombre del proceso" => "Process name",
        "Nuevo perfil" => "New profile",
        "Pausar nivelación" => "Pause leveling",
        "Perfil" => "Profile",
        "Perfiles" => "Profiles",
        "Personalizado" => "Custom",
        "Picos reducidos" => "Peaks reduced",
        "Primero" => "Foreground",
        "Prioridad de audio" => "Audio priority",
        "Prioridad" => "Priority",
        "Procesar la mezcla de esta salida" => "Process this output",
        "Quitar" => "Remove",
        "Reduce o pausa la música cuando empieza un vídeo o detecta voz." => {
            "Lower or pause music when video starts or speech is detected."
        }
        "Reducir pasajes de sonoridad alta" => "Turn down loud passages",
        "Reducir picos detectados" => "Reduce detected peaks",
        "Reducir picos" => "Reduce peaks",
        "Reemplazar" => "Replace",
        "Reiniciar medición tras silencio" => "Reset measurement after silence",
        "Relajación" => "Release",
        "Renombrar perfil" => "Rename profile",
        "Renombrar" => "Rename",
        "Reproduce audio para ver sus canales aquí." => "Play audio to see your channels here.",
        "Origen" => "Source",
        "Restablecer valores" => "Reset defaults",
        "Restaurar después de" => "Restore after",
        "Restaurar los volúmenes al detener KAudio" => "Restore volumes when KAudio stops",
        "Salida predeterminada" => "Default output",
        "Salida 1" => "Output 1",
        "Salida 2 (opcional)" => "Output 2 (optional)",
        "Salida procesada" => "Processed output",
        "Salida" => "Output",
        "Salir de KAudio" => "Quit KAudio",
        "Selecciona un perfil" => "Choose a profile",
        "Seleccionar salida en Windows" => "Select output in Windows",
        "Separadas por comas" => "Comma-separated",
        "Simular ajustes" => "Simulate settings",
        "Sin aplicaciones de audio" => "No audio applications",
        "Solo estas aplicaciones" => "Only these applications",
        "Solo prioridades" => "Priorities only",
        "Sonoridad objetivo" => "Loudness target",
        "Suaviza picos y limita al 35 % la salida principal de Windows." => {
            "Softens peaks and caps the default Windows output at 35%."
        }
        "Suavizar la mezcla con varias fuentes" => "Balance overlapping sources",
        "Tamaño de bloque" => "Block size",
        "Techo del limitador" => "Limiter ceiling",
        "Techo digital por aplicación" => "Per-application peak ceiling",
        "Tiempo de recuperación del fondo" => "Background recovery time",
        "Umbral de silencio" => "Silence threshold",
        "Umbral de voz" => "Voice threshold",
        "Umbral para detectar actividad" => "Activity threshold",
        "Usa los valores de tus ajustes." => "Uses your saved settings.",
        "Usar la salida virtual de KAudio" => "Use KAudio virtual output",
        "Varias fuentes" => "Multiple sources",
        "Velocidad de corrección" => "Rate of gain change",
        "Ventana" => "Window",
        "Volumen máximo de Windows" => "Maximum Windows volume",
        "Voz" => "Voice",
        "Ya existe un perfil con ese nombre." => "A profile with that name already exists.",
        "Pausar música" => "Pause music",
        "Bajar la música" => "Lower music",
        "Sin perfil" => "No profile",
        " cuadros" => " frames",
        "Usar mezcla por aplicaciones" => "Start mixing apps",
        "Prueba de voz y música" => "Voice and music preview",
        "Escucha la misma frase con y sin prioridad de voz en la salida elegida." => {
            "Hear the same phrase with and without voice priority on your chosen output."
        }
        "Mezcla original" => "Original mix",
        "Voz en primer plano" => "Prioritize voice",
        "Detener prueba" => "Stop preview",
        "Guardar diagnóstico local" => "Save local diagnostics",
        "Limita la salida elegida. Al desactivar el límite conserva el volumen actual." => {
            "Caps the selected output. Switching it off preserves the current volume."
        }
        "Mezcla" => "Mix",
        "Escala de interfaz" => "Interface scale",
        "Animaciones" => "Animations",
        "Aplicaciones" => "Apps",
        "Baja poco a poco las aplicaciones que saturan una y otra vez. Un golpe suelto no cambia nada." => {
            "Gradually lowers apps that keep peaking. A single hit changes nothing."
        }
        "Cambiaste su volumen a mano y KAudio lo respeta." => {
            "You changed its volume by hand and KAudio respects it."
        }
        "Comparar sin ajuste" => "Compare without processing",
        "Conectando" => "Connecting",
        "Es un ajuste de Windows y se aplica al momento." => {
            "This is a Windows setting and applies right away."
        }
        "Juego protegido" => "Protected game",
        "Juego protegido: no baja por otras aplicaciones." => {
            "Protected game: other apps do not lower it."
        }
        "Las aplicaciones más altas que este nivel bajan. Más a la derecha, menos corrección." => {
            "Apps louder than this level are lowered. Further right means less correction."
        }
        "Limitar volumen de Windows" => "Limit Windows volume",
        "Los juegos en Auto no bajan por otras aplicaciones y conservan sus golpes y ambientes." => {
            "Games set to Auto are not lowered by other apps and keep their impacts and ambience."
        }
        "Nada suena ahora mismo." => "Nothing is playing right now.",
        "Nivelación activa" => "Leveling is on",
        "Nivelación en pausa" => "Leveling is paused",
        "Prioridades" => "Priorities",
        "Proteger juegos" => "Protect games",
        "Que no los baje" => "Stop lowering them",
        "Silenciada en Windows" => "Muted in Windows",
        "Simulando ajustes" => "Simulating",
        "Sin nivelar" => "Not leveled",
        "Sonando" => "Playing",
        "Tus aplicaciones suenan con su volumen original. Pulsa el botón para empezar." => {
            "Your apps play at their original volume. Press the button to start."
        }
        "Volver a nivelar" => "Level again",
        "Windows baja los demás sonidos durante las llamadas" => {
            "Windows lowers other sounds during calls"
        }
        "Windows baja un 80 % los demás sonidos cuando empieza una llamada." => {
            "Windows lowers other sounds by 80% when a call starts."
        }
        "sin cambios" => "no change",
        _ => es,
    }
}

#[macro_export]
macro_rules! localized_format {
    ($es:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() { format!($en $(, $arg)*) } else { format!($es $(, $arg)*) }
    };
}
