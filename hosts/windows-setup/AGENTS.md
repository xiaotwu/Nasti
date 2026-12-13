# AGENTS.md — `hosts/windows-setup` (Windows installer)

`Nasti-x64-setup.exe`: installs Nasti for the current user on Windows 11 or later (x64), applies
in-app updates and uninstalls (the installed copy is `uninstall.exe`). A Rust program whose
window is a frameless WebView2 page.

## Contents

```
build.rs            packs NASTI_SETUP_STAGE (nasti.exe and its resources) into the executable,
                    with Brotli; icon, version (from tauri.conf.json) and manifest
src/main.rs         flags and modes: install, update (/P /S /UPDATE /R /ARGS, --lang), uninstall
src/install.rs      install, update and uninstall steps
src/payload.rs      reading the packed files; replacing files that are in use
src/system.rs       uninstall entry (HKCU), shortcuts, known folders, running copies, folder picker
src/ui.rs           window, page protocol (nasti://), commands from the page
src/ui/index.html   the page: install, update, reinstall, uninstall, progress, done, errors
```

## Rules

- Nasti's updater runs this installer with the NSIS-style flags of the Tauri updater
  (`/P /UPDATE /R /ARGS …`) followed by `--lang <zh-CN|en>`; keep accepting them.
- The art is the approved startup atlas and Rhine Lab mark from `assets/foundry-art/desktop`,
  embedded unchanged; colours follow `packages/nasti-ui/src/theme/tokens.css`.
- Uninstalling removes only what was installed: the library, Vault, settings and caches stay.
- Installs per user, without administrator rights (`asInvoker`).

## Verify

```powershell
cargo test -p nasti-setup
.\script\build_and_run.ps1 -Build
```
