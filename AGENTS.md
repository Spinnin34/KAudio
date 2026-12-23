# Normas para agentes en KAudio

## Commits

- Cada cambio terminado se guarda en su propio commit y se sube a `main` en https://github.com/Spinnin34/KAudio sin que haga falta pedirlo.
- Antes del commit deben pasar `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` y `cargo test --locked`. Si el cambio solo toca documentación, no hace falta.
- Los mensajes van en español y dicen qué cambia.
- El repositorio es público: no subas claves, datos personales, `dist/`, `target/` ni `.idea/`. No uses `git push --force`.

## Lista de cambios

- Con cada cambio que note quien usa la aplicación, añade una línea en `CHANGELOG.md`, dentro de `## [Sin publicar]` y en el mismo commit. Escríbela en español sencillo: qué se ha añadido, cambiado o arreglado.

## Releases

Publica una release cuando la persona la pida:

1. Sube la versión en `Cargo.toml`, actualiza `Cargo.lock` con `cargo check` y cambia los números de versión del `README.md`.
2. Pasa lo que haya en `## [Sin publicar]` a una sección `## [X.Y.Z] - AAAA-MM-DD` y deja vacía la primera. Revisa `git log` desde la etiqueta anterior para que no falte nada.
3. Haz el commit, súbelo y sube la etiqueta: `git tag vX.Y.Z` y `git push origin vX.Y.Z`.
4. `.github/workflows/release.yml` pasa las pruebas, compila `KAudio-X.Y.Z-Setup-x64.exe` y publica la release con esa sección como descripción. Comprueba que termina bien y que el instalador aparece en la release.
