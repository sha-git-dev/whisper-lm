# WhisperLM

Private, GPU-accelerated Windows voice dictation, automatic meeting recording, multi-speaker separation, and local AI summarization powered by **whisper.cpp (Vulkan)**, **Silero VAD (ONNX)**, and **llama.cpp (Vulkan)**.

[![Holding Ctrl and Win while talking: WhisperLM types the sentence and drops the "um"s](docs/video/readme.webp)](https://sharif-git-dev.github.io/whisper-lm/#film)

- **Watch it work, 49 seconds with sound:** https://sharif-git-dev.github.io/whisper-lm/#film
- **Website & Download:** https://sharif-git-dev.github.io/whisper-lm/
- **New, built in Rust, for Windows, Mac and Linux (preview):** https://github.com/sharif-git-dev/whisper-lm/releases/tag/v0.3.0-preview.5
- **Latest Windows Release:** https://github.com/sharif-git-dev/whisper-lm/releases/latest

## The Rust version
The next WhisperLM is being rebuilt in **Rust** (Tauri 2, with a React interface). Its code is in [`desktop/`](desktop), and you can download the preview for [Windows](https://github.com/sharif-git-dev/whisper-lm/releases/download/v0.3.0-preview.5/WhisperLM-Preview-Setup.exe), [Mac with an Apple chip](https://github.com/sharif-git-dev/whisper-lm/releases/download/v0.3.0-preview.5/WhisperLM-Mac-Apple-chip.dmg) [Mac with an Intel chip](https://github.com/sharif-git-dev/whisper-lm/releases/download/v0.3.0-preview.5/WhisperLM-Mac-Intel.dmg), [Ubuntu and Debian](https://github.com/sharif-git-dev/whisper-lm/releases/download/v0.3.0-preview.5/WhisperLM-Linux.deb) or [other Linux systems](https://github.com/sharif-git-dev/whisper-lm/releases/download/v0.3.0-preview.5/WhisperLM-Linux.AppImage). It installs next to the current version and leaves its data alone.

![The Rust preview in its Glass design](docs/rust/glass.webp)

- **Four designs:** Midnight, Glass, Comic and Paper, each with its own layout.
- **Record a screen or one app:** every screen and open window is shown with a live preview before you start.
- **Meetings play inside the app:** video, sound wave, transcript and summary on one page.
- **Dictionary suggestions** with a plain yes or no.
- **Works without a graphics card:** a small app plus a speech model from 78 MB to 1.6 GB. If the current WhisperLM is installed, the preview uses its Vulkan engine. On Macs with an Apple chip it uses the built-in graphics through Metal.
- **Tells you when it fails:** if a dictation doesn't come through, the bar says so within seconds and keeps the recording so you can try again.
- **Your choice of engine:** local Whisper, or your own key for Gemini, OpenAI, Groq, Deepgram or any OpenAI-compatible service. Nothing is uploaded until you approve it.

Not in the preview yet: automatic call detection, speaker labels, live transcription while you talk, and in-app updates.

**On a Mac** (macOS 13 or newer): the Mac version is new. It has been tested on GitHub's Mac computers, but not yet with a real microphone on someone's own Mac. It isn't signed by Apple, so the first time you open it, go to **System Settings > Privacy & Security** and click **Open Anyway**. The app then asks for the microphone, for Accessibility (so it can type for you), and for screen recording if you record calls. Hold **Control + Command** to talk.

**On Linux** (Ubuntu 22.04, Debian 12 or newer, 64-bit, processor from about 2014 or later): hold **Ctrl + Super** to talk. It has been tested on a GitHub computer with an X11 desktop. On Wayland, which many new systems use, apps can't listen for keys, so the app gives you a command to put on a shortcut in your system settings. After you stop, press **Ctrl + V** if the text doesn't appear by itself. Screen video works on X11 only and needs FFmpeg.

## Key Features (current version)
- **Push-to-Talk & Hands-Free (`Ctrl + Win`):** Hold `Ctrl + Win` anywhere on Windows to dictate immediately with a crisp activation pop cue, or double-tap `Ctrl + Win` to stay hands-free until tapped again.
- **Minimal Floating Bar:** A tiny outlined capsule that grows in ~0.1 s into a black capsule with voice-reactive bars while you talk, shows a spinner while it finishes, and snaps back when done. Hover it for a mic button, a quick-record button, and a `Dictate Ctrl + Win` hint. Dock it at the bottom center or upright on the right edge (right-click the bar), or drag it anywhere.
- **English Accuracy + Arabic On/Off Switch:** Runs `Whisper large-v3-turbo` with beam search (`--beam-size 5`), anti-aliased 16 kHz microphone conditioning, and a 1-click **Arabic + English** toggle in **Settings** and the system tray so pure English mode stays locked to English while bilingual mode supports mixed Arabic + English.
- **Self-Learning Dictionary:** WhisperLM learns the names, acronyms, and tech terms you actually say from your past dictations, the cleanup step's corrections, and (if installed) your local Wispr Flow history and dictionary. It refreshes automatically every few dictations; pin or dismiss any learned term on the **Dictionary** page.
- **Text Ready When You Stop Talking:** Finished phrases are transcribed and polished in the background *while you're still speaking* (cut at natural pauses), so only the last few seconds remain when you release the hotkey. Short phrases skip the LLM pass entirely.
- **Never Lose a Dictation:** If you click away while WhisperLM is finishing, it re-focuses the window you started in before pasting; if that window is gone, the text stays on your clipboard with a “press Ctrl+V” hint.
- **Follows Your Monitor:** The floating pill moves to whichever display you're working on.
- **Automatic Meeting Detection & Dual-Stream Capture:** Detects Google Meet, Zoom, Microsoft Teams, Discord, WhatsApp, Webex, and Slack calls automatically, recording both your microphone and system audio via WASAPI loopback.
- **Screen & App-Window Recording** (in this source code and in the Rust preview, not in the v0.2.5 download): Click the bar's record button to choose audio only, a whole screen, or one app window. Video is saved locally as an MP4 next to its transcript and summary, with system audio and your mic in sync. Video files are never cloud-synced.
- **Multi-Speaker Attribution & Local Summaries:** Separates `You` vs remote speakers (`Speaker 1`, `Speaker 2`, ...) and summarizes full transcripts locally into structured **Overview**, **Key Points**, **Decisions**, and **Action Items** via `Qwen3-4B-Instruct-2507`.
- **History on Your PC, Optional Cloud Copy:** Recording, speech recognition and AI formatting all run on your machine, and history is saved in `%APPDATA%\WhisperLM` (`Today`, `This Week`, `This Month`, `All`). If Google Drive, OneDrive or Dropbox is set up, a backup of your **text** (dictations, transcripts and dictionary, never audio or video) is kept in your own folder there by default. Choose another folder, your own **Firebase**, a **GitHub private Gist**, or **Off** in **Settings → Cloud Backup**. No WhisperLM account exists.
- **Automatic In-App Updates:** Checks GitHub Releases cleanly and prompts when a new version is ready (`Update Now` downloads, upgrades cleanly keeping your data/models intact, and relaunches).
- **Launch at Windows Startup:** Starts silently in the system tray when you sign in to Windows (toggleable anytime from **Settings** or the tray menu).

## Quick Install

### Option 1: Windows Installer (.exe) & Portable App
Download **`WhisperLM-Setup.exe`** from the [Releases page](https://github.com/sharif-git-dev/whisper-lm/releases/latest) and run it directly—no zip extraction or Python needed (or grab **`WhisperLM-Windows-x64.zip`** if you prefer a portable folder). On first launch, WhisperLM opens automatically and downloads required AI models into `models/`.

### Option 2: Run from Source
```powershell
git clone https://github.com/sharif-git-dev/whisper-lm.git
cd whisper-lm
powershell -ExecutionPolicy Bypass -File scripts\setup.ps1
wscript start_silent.vbs
```

To build a portable release zip yourself:
```powershell
powershell -ExecutionPolicy Bypass -File scripts\build_release.ps1
```

## About & Support
WhisperLM is free, with no paid version and nothing locked.

If it saves you time and you'd like to say thanks, you can [buy me a coffee with crypto](https://sharif-git-dev.github.io/whisper-lm/#support) (Bitcoin, Ethereum, Solana, Tron, Litecoin, Dogecoin or XRP). The same addresses are in the app under **About**. Telling a friend or starring the repo helps just as much.

## License
[MIT](LICENSE). WhisperLM is built on whisper.cpp, llama.cpp, OpenAI Whisper, Qwen3, Silero VAD and Qt; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
