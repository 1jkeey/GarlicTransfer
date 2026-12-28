*Читать на русском: [README.md](README.md)*

# GarlicTransfer (Russian Localization + Simple Mode)

A community fork of [earthonion/GarlicTransfer](https://github.com) featuring full Russian localization and a streamlined 4-step "Simple Mode" UI for transferring, backing up, and editing PS5 saves on PC over a local network (works on the latest official PS5 firmware without jailbreak).

## Key Additions
* **Full Russian Localization:** Complete translation of the UI, Guided Save wizard, settings, error codes, queue status, and built-in help (`src/locales/ru-RU.ts`).
* **Simple Mode by Default:** Simplifies the sidebar into 4 sequential steps (*Connect PS5 → Download Saves → Decrypt / Edit → Upload to PS5*).
* **1-Click Advanced Mode:** Switch back to all tabs (Guided Save, History, Crypto, Settings, Help) via the **⚙️ Расширенный режим** button.
* **Lightweight Tauri Architecture:** Built on Tauri (Rust + TypeScript) with embedded Windows Python and required dependencies included.

## Downloads
Pre-built Windows binaries (`Portable` and `Setup`) are available on the **[Releases](https://github.com)** page.

## Modified Files
All networking, socket handling, and Python save encryption/decryption logic remain 100% untouched from upstream. Only UI, localization, and update-endpoint metadata were added/modified:
* `src/locales/ru-RU.ts` — Russian translation catalog (synced to Rust backend via `scripts/backend-texts.cjs`).
* `src/simple_mode.js` — Simple/Advanced mode sidebar toggle logic.
* `src/index.html` — Locale registration and mode toggle button.
* `src-tauri/core/src/project.rs`, `src-tauri/tauri.conf.json`, `package.json`, `scripts/build-portable.mjs` — Fork repository endpoints and packaging configuration.

## License
Distributed under the original **GPL-3.0** license. All core functionality belongs to [earthonion](https://github.com).
