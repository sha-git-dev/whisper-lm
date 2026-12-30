# WhisperLM Desktop (Rust + Tauri)

A fast, local-first Rust and Tauri desktop edition of WhisperLM for **Windows**, **macOS** and **Linux**. Data, downloaded models, and recordings live under the `app.whisperlm` local data directory (automatically migrating any existing `app.whisperlm.preview` data on first launch while leaving legacy Windows Qt installs untouched).

## System requirements before downloading

| Target | What you need | Notes |
| --- | --- | --- |
| **Windows** | Windows 10 or 11 x64, WebView2, Microsoft Visual C++ x64 runtime (`MSVCP140.dll`), microphone | Built and tested on Windows x64; carries its own Vulkan engines, so speech runs on the graphics card without another app |
| **macOS** | macOS 13+ (Apple Silicon `arm64` or Intel `x86_64`), Microphone & Accessibility permissions, Screen Recording for calls | Built and tested on GitHub's macOS 15 machines for both chips. Not signed by Apple: allow it once under System Settings > Privacy & Security |
| **Linux** | x86_64 with AVX2, glibc 2.35+ (Ubuntu 22.04, Debian 12), WebKitGTK 4.1, PulseAudio or PipeWire | `.deb` and `.AppImage`, tested on X11. On Wayland, bind a desktop shortcut to `whisperlm-desktop --toggle`; no screen video there yet |
| **Media import** | PCM/float WAV (8–192 kHz, 1–8 ch, up to 30 min) natively; MP4, WebM, MKV, MP3, M4A, OGG with FFmpeg | On Windows and Linux, screen video also uses FFmpeg. On a Mac the bundled helper films the screen and reads MP4, MOV, M4A, MP3, AAC and AIFF by itself |

Allow ~350 MB for the app and working files, plus the speech model and saved recordings. The portable CPU build disables machine-specific AVX/AVX2 flags so it runs cleanly on older processors with **no dedicated GPU required**.

| Local CPU model | File | Download | Suggested system RAM | Best for |
| --- | --- | ---: | ---: | --- |
| **Whisper Tiny** | `ggml-tiny.bin` | 78 MB | 4 GB | Older PCs / laptops with limited RAM |
| **Whisper Base** | `ggml-base.bin` | 148 MB | 6 GB | Everyday fast offline dictation |
| **Whisper Small** | `ggml-small.bin` | 488 MB | 8 GB | Stronger accuracy on names, accents, and Arabic |
| **Whisper Large v3 Turbo** | `ggml-large-v3-turbo.bin` | 1,625 MB | 16 GB | Highest local multilingual accuracy |

## What's included

- **Floating FlowPill Dock & Stealth Background Modes** — Matches WhisperLM's minimal floating capsule: rests as a tiny `46×10 px` outlined bar along the bottom or right edge (click-through transparent canvas, `WS_EX_NOACTIVATE`, multi-monitor screen-follow, work-area clamping, stays above the Windows taskbar and custom topmost bars, drag-to-reposition), smoothly fades resting opacity from **100% down to 0%** (invisible & click-through until you dictate), lets you turn off hover buttons or hide the bar completely in background mode, glows pulsing blue when locked onto a text field (plus a featherweight native pulsing blue cursor indicator on Windows) or warns `"No text field · will copy"` up front, shows live streaming phrase previews on warm GPU engines, offers a **Not pasted — copy?** prompt when no text field is focused, adapts to all four themes, and includes a native right-click context menu.
- **Launch with Computer** — Registers automatically during Windows installation (launching silently into the system tray with `--startup`) and provides a prominent top-of-Settings status card & toggle across Windows (including Windows Startup Apps block detection), macOS (`LaunchAgents`), and Linux (XDG autostart).
- **Automatic In-App Updates** — Checks GitHub Releases on every launch and every 6 hours in the background, displaying a snoozeable **Update now** banner plus manual **Check for updates** buttons in Settings, About, and the system tray. Verifies SHA-256 and performs a clean in-place passive upgrade (`/P /UPDATE /R`) on Windows.
- **Live Pause-Chunked Dictation & Instant Activation** — Pre-warmed Web Audio pop cue and optimistic immediate listening state eliminate startup lag; warm local Vulkan GPU engines pre-transcribe finished phrases at natural pauses in the background (with an opt-in setting to type completed phrases as you pause, without backspacing).
- **Hold-to-Talk & Toggle Shortcuts + Auto-Paste + Background Mute** — `Ctrl + Win` (Windows, Wispr Flow style with Start Menu masking and double-tap hands-free lock), `Right Ctrl`, `F9`, `F8`, `Ctrl/⌘ + Shift + Space`, `Ctrl/⌘ + Shift + J`, plus Unicode clipboard paste (`Ctrl/⌘ + V`) with automatic clipboard restore, UI Automation edit-field checking on Windows, and optional automatic Windows background-audio muting during dictation (on by default, skipped during meetings, restores exact devices on stop/error/exit).
- **Explicit Transcription Model Labels & Persistent Vulkan GPU Acceleration** — Every model displays its exact name and model ID. The Windows app carries its own Vulkan GPU engines and also finds the models of an installed WhisperLM (`Whisper Large v3 Turbo · Vulkan GPU`, `Whisper Large v3 · Vulkan GPU`, and `Qwen 3 4B · Local Vulkan`), keeps `whisper-server.exe` and `llama-server.exe` warm in VRAM (with automatic Win32 Job Object cleanup on exit) for ~100–300 ms responses, and also accelerates downloaded GGML models (`tiny`/`base`/`small`/`large-v3-turbo`) on the Vulkan GPU when available.
- **Built-in Cloud APIs & Bring-Your-Own Custom API** — Optional **Google Gemini (`gemini-3.8-flash`)**, **OpenAI (`gpt-transcribe`)**, **Groq (`whisper-large-v3-turbo` / `whisper-large-v3`)**, plus a **Custom API** builder supporting any OpenAI-compatible audio endpoint (Fireworks, Together, DeepInfra, Mistral, local whisper-server), Gemini model, or Deepgram endpoint.
- **AI Text Cleanup & Meeting Summaries** — Bilingual English + Arabic cleanup (Arabic script or Latin transliteration) and structured meeting summaries using local Qwen 3 4B or a configured cloud/custom LLM.
- **Meetings Studio** — Microphone + Windows WASAPI system audio mixing, visual **Screen & Active App Capture Picker** with live thumbnail previews (**All Screens**, individual monitors, and strictly filtered active visible app windows — excluding cloaked/background/shell windows), inline `<video>` playback, interactive 88-bar clickable waveform scrubber, playback speed (`1x`–`2x`), searchable recording picker, and separated Transcript / Summary / Original tabs.
- **Dictionary** — Top suggestion box with Yes / No buttons, smooth add animation, custom terms, and dismissal reset.
- **Four Distinct Theme Layouts** — **Midnight** (obsidian sidebar), **Glass** (frosted pastel + floating bottom dock), **Comic** (yellow desk + colorful folder tabs + ink sheet), and **Paper** (editorial newspaper masthead + serif type).
- **Cloud Backup & Read-Only Migration** — Conflict-safe JSON sync to Google Drive, OneDrive, Dropbox, iCloud Drive, or any local folder, plus optional read-only import of dictionary & history from an existing WhisperLM install.
- **Collapsed Support Section** — Under About, **Buy me a coffee** starts collapsed and expands on click to show currency options.

## Privacy & storage

- Local CPU and Vulkan GPU models run 100% offline on your device.
- External APIs are strictly opt-in. API keys stay in memory for the current session only and are never written to `localStorage`. You approve each cloud upload before audio leaves your device.
- App data, models, and recordings are stored under the `app.whisperlm` local data directory.

## Build and test

Install Node 22.12+, stable Rust, CMake, and LLVM (`libclang`). On Windows install Visual Studio C++ Build Tools, Windows SDK, and WebView2. On macOS install Xcode Command Line Tools, then build the two bundled programs first: `src-tauri/macos/build.sh aarch64-apple-darwin` (or `x86_64-apple-darwin`). On Linux install the packages listed in [`desktop-release.yml`](../.github/workflows/desktop-release.yml) and run `src-tauri/linux/build.sh x86_64-unknown-linux-gnu` first.

```sh
cd desktop
npm ci
npm test
npm run build
cd src-tauri
cargo test --locked
cd ..
npm run tauri build -- --bundles nsis   # Windows
npm run tauri build -- --bundles dmg    # macOS
npm run tauri build                     # Linux (.deb and .AppImage)
```
