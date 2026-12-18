*Читать на русском: [README.md](README.md)*

# GarlicTransfer (Russian Localization + Simple Mode)

A community fork of [earthonion/GarlicTransfer](https://github.com "earthonion GarlicTransfer github") featuring full Russian localization and a streamlined 4-step "Simple Mode" UI for transferring, backing up, and editing PS5 saves on PC over a local network (works on the latest official PS5 firmware without jailbreak).

## Key Additions
* **Full Russian Localization:** Complete translation of the UI, settings, error codes, queue status, and built-in help (`electron/locales/ru-RU.js`).
* **Simple Mode by Default:** Simplifies the sidebar into 4 sequential steps (*Connect PS5 → Download Saves → Decrypt / Edit → Upload to PS5*).
* **1-Click Advanced Mode:** Switch back to all tabs, history, themes (`Chill Onion` / `Garlic Classic`), and advanced settings via the **⚙️ Расширенный режим** button.
* **Fork-Linked Updater:** Built-in update checks point directly to this repository (`1jkeey/GarlicTransfer`) so users keep the Russian localization on future updates (`Setup` updates automatically; `Portable` opens the release page to replace the `.exe` manually).
* **Standalone Windows Builds:** Pre-compiled with embedded Python 3.12.7 and required dependencies included.

## Downloads
Pre-built Windows binaries (`GarlicTransfer Portable (version).exe` and `GarlicTransfer Setup (version).exe`) are available on the **[Releases](https://github.com "1jkeey GarlicTransfer latest release")** page.

## Modified Files
All networking, socket handling, and Python save encryption/decryption logic (`poc/dt_*.py`) remain 100% untouched from upstream. Only UI, localization, and update-endpoint files were added/modified:
* `electron/locales/ru-RU.js` — Russian translation catalog.
* `electron/simple_mode.js` — Simple/Advanced mode sidebar toggle logic.
* `electron/updates.cjs` — Points the update checker to `1jkeey/GarlicTransfer`.
* `electron/i18n.js`, `electron/config.cjs`, `electron/index.html` — Locale registration and mode toggle button.
* `package.json`, `build.bat` — Packaging configuration for `ru` locale.

## License
Distributed under the original **GPL-3.0** license. All core functionality belongs to [earthonion](https://github.com "earthonion github").
