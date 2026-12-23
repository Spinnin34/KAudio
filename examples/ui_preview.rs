//! Guarda capturas de la interfaz con datos de muestra: `ui_preview <carpeta>`.
//! `ui_preview --motion <carpeta>` guarda los fotogramas de un recorrido animado.
//! `ui_preview --window` abre la ventana real en simulación y `--hidden` la deja en la bandeja.
use kaudio::app::preview::{Scene, capture, drag, record, window};

fn main() -> anyhow::Result<()> {
    if let Some(flag @ ("--window" | "--hidden")) = std::env::args().nth(1).as_deref() {
        return window(flag == "--hidden");
    }
    if std::env::args().nth(1).as_deref() == Some("--motion") {
        // Entrada, cambio de modo, elección de aplicación, ajustes y pausa.
        let folder =
            std::path::PathBuf::from(std::env::args().nth(2).unwrap_or_else(|| ".".into()));
        std::fs::create_dir_all(&folder)?;
        let clicks = [
            (45, 545.0, 772.0),
            (75, 172.0, 400.0),
            (105, 44.0, 228.0),
            (125, 160.0, 266.0),
            (150, 44.0, 154.0),
            (180, 764.0, 60.0),
        ];
        return record(&folder, Scene::Active, 1180, 860, &clicks, 0..225);
    }
    let folder = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    std::fs::create_dir_all(&folder)?;
    for (name, scene, width, height) in [
        ("activo", Scene::Active, 1180, 860),
        ("pausa", Scene::Paused, 1180, 860),
        ("vacio", Scene::Empty, 1180, 860),
        ("estrecho", Scene::Active, 720, 1180),
        ("ajustes-niveles", Scene::Settings(0), 1180, 860),
        ("ajustes-escucha", Scene::Settings(1), 1180, 860),
        ("ajustes-salida", Scene::Settings(2), 1180, 860),
        ("ajustes-prioridad", Scene::Settings(3), 1180, 860),
        ("ajustes-voz", Scene::Settings(4), 1180, 860),
        ("ajustes-perfiles", Scene::Settings(5), 1180, 860),
        ("ajustes-ventana", Scene::Settings(6), 1180, 860),
    ] {
        capture(&folder.join(format!("{name}.png")), scene, width, height)?;
    }
    // El tope del juego baja desde arriba y el de Spotify se quita.
    drag(&folder.join("tope.png"), (650.0, 140.0), (650.0, 330.0))?;
    drag(&folder.join("barra.png"), (1040.0, 270.0), (950.0, 270.0))?;
    drag(&folder.join("sin-tope.png"), (491.0, 386.0), (491.0, 110.0))?;
    Ok(())
}
