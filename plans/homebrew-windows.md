# Plan: Homebrew + Windows

Repo: https://github.com/roydev-dw/Promsole (main). Tap: https://github.com/roydev-dw/homebrew-tap (lo crea el usuario, vacío).

## A. Windows (src/)
- portable-pty ya soporta ConPTY. Aislar con `#[cfg(unix)]` / `#[cfg(windows)]` todo lo unix: shell.rs (zsh/bash, ZDOTDIR, rcfiles, OSC 133/7 hooks, señales), cmdcheck.rs (bits de ejecución, `$SHELL -ilc`), git.rs/nvm, rutas `~`, `open`/Finder.
- Intérprete por defecto en Windows: `pwsh.exe` si está en PATH, si no `powershell.exe`. Integración: script de perfil temporal que define `prompt` emitiendo OSC 133 A/B/D y OSC 7 (cwd) igual que los hooks de zsh. Configuración > Funciones: selector de intérprete (Automático, PowerShell, cmd, Git Bash, WSL) sólo en Windows.
- cmdcheck en Windows: PATH separado por `;`, PATHEXT (.exe .cmd .bat .ps1), `Get-Command` opcional; builtins de PowerShell/cmd.
- Atajos: ⌘ → Ctrl en Windows (egui `Modifiers::command` ya lo mapea; revisar textos de UI "⌘" → "Ctrl+").
- Ventana: sin barra de título nativa de macOS; traffic lights → botones propios minimizar/maximizar/cerrar a la derecha en Windows.
- Datos: `dirs::data_dir()/Promsole` (APPDATA). Icono .ico embebido (build.rs con winres NO: sin crates nuevos → dejar icono por defecto o usar `windows_subsystem = "windows"` en main.rs).
- Verificación local: `rustup target add x86_64-pc-windows-msvc && cargo check --target x86_64-pc-windows-msvc` + build en CI windows-latest.

## B. CI / releases / cask
- `.github/workflows/ci.yml`: push/PR → `cargo test` en macos-14 y windows-latest.
- `.github/workflows/release.yml`: tag `v*` → macOS: build aarch64 + x86_64, `lipo` universal, `bundle.sh` (parametrizar ruta del binario), `ditto -c -k --keepParent Promsole.app Promsole-<ver>-macos.zip`; Windows: `promsole.exe` en `Promsole-<ver>-windows-x64.zip`; sha256 de cada zip; crea GitHub Release con los archivos (softprops/action-gh-release).
- `packaging/homebrew/promsole.rb` (cask plantilla): url del zip del release, sha256, `app "Promsole.app"`, `postflight` que quita la cuarentena (`xattr -dr com.apple.quarantine`), `zap trash: ~/Library/Application Support/Promsole`. Script `scripts/update-cask.sh <ver>` que descarga el zip, calcula sha256 y escribe el cask en el repo del tap.
- Versión 0.1.0 en Cargo.toml e Info.plist desde Cargo.toml.
