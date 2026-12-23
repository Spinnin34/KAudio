//! Mide cuánto mueve KAudio el volumen de un juego simulado (determinista, sin tocar el audio real).
use kaudio::{
    config::Config,
    dsp::{SILENCE_DB, db},
    mix::{ChannelMix, MixMode},
};

fn main() {
    println!(
        "{:<10} {:<22} {:>9} {:>12} {:>14}",
        "MODO", "ESCENA", "MEDIA dB", "OSCILA dB", "RECORRIDO dB/min"
    );
    for (label, mode) in [
        ("balanced", MixMode::Balanced),
        ("gaming", MixMode::Gaming),
        ("gentle", MixMode::Gentle),
    ] {
        for (scene, level) in [
            ("combate", combat as fn(usize) -> f32),
            ("diálogo y silencios", dialogue),
            ("música densa", music),
        ] {
            let mut config = Config::default();
            mode.apply(&mut config);
            let mut mix = ChannelMix::default();
            let mut track = Vec::new();
            for step in 0..20 * 120 {
                let peak_db = level(step);
                mix.prepare(&config, peak_db, 1.0, 50.0);
                let gain = mix.finish(&config, 0.0, 0.0, 50.0);
                // El primer medio minuto sirve para aprender el nivel de la aplicación.
                if step >= 20 * 30 {
                    track.push(db(gain.target(1.0)));
                }
            }
            let mean = track.iter().sum::<f32>() / track.len() as f32;
            let low = track.iter().copied().fold(f32::MAX, f32::min);
            let high = track.iter().copied().fold(f32::MIN, f32::max);
            let travel: f32 = track.windows(2).map(|pair| (pair[1] - pair[0]).abs()).sum();
            println!(
                "{label:<10} {scene:<22} {mean:>9.1} {:>12.1} {:>14.1}",
                high - low,
                travel / 1.5
            );
        }
    }
}

fn noise(step: usize) -> f32 {
    let mut x = step as u32 ^ 0x9e37_79b9;
    x = x.wrapping_mul(0x85eb_ca6b) ^ (x >> 13);
    x = x.wrapping_mul(0xc2b2_ae35) ^ (x >> 16);
    (x % 1000) as f32 / 1000.0 - 0.5
}

fn combat(step: usize) -> f32 {
    // Golpes cada 0,6 s sobre música y ambiente, con una calma cada 20 s.
    let bed = if step % 400 < 280 { -17.0 } else { -30.0 };
    let hit = step % 400 < 280 && step % 12 < 2;
    if hit {
        -2.0 + noise(step) * 3.0
    } else {
        bed + noise(step) * 8.0
    }
}

fn dialogue(step: usize) -> f32 {
    match step % 260 {
        0..=69 => -14.0 + noise(step) * 12.0,
        70..=189 => SILENCE_DB,
        _ => -26.0 + noise(step) * 6.0,
    }
}

fn music(step: usize) -> f32 {
    -6.0 + noise(step) * 8.0
}
