# WhisperLM

Private, GPU-accelerated Windows voice dictation, automatic meeting recording, multi-speaker separation, and local AI summarization powered by **whisper.cpp (Vulkan)**, **Silero VAD (ONNX)**, and **llama.cpp (Vulkan)**.

- **Website & Download:** https://sharif-git-dev.github.io/whisper-lm/
- **Latest Windows Release:** https://github.com/sharif-git-dev/whisper-lm/releases/latest

## Key Features
- **Push-to-Talk & Hands-Free (`Ctrl + Win`):** Hold `Ctrl + Win` anywhere on Windows to dictate immediately with a crisp activation pop cue, or double-tap `Ctrl + Win` to stay hands-free until tapped again.
- **Minimal Floating Bar:** A tiny outlined capsule that grows in ~0.1 s into a black capsule with voice-reactive bars while you talk, shows a spinner while it finishes, and snaps back when done. Hover it for a mic button, a quick-record button, and a `Dictate Ctrl + Win` hint. Dock it at the bottom center or upright on the right edge (right-click the bar), or drag it anywhere.
- **English Accuracy + Arabic On/Off Switch:** Runs `Whisper large-v3-turbo` with beam search (`--beam-size 5`), anti-aliased 16 kHz microphone conditioning, and a 1-click **Arabic + English** toggle in **Settings** and the system tray so pure English mode stays locked to English while bilingual mode supports mixed Arabic + English.
- **Self-Learning Dictionary:** WhisperLM learns the names, acronyms, and tech terms you actually say from your past dictations, the cleanup step's corrections, and (if installed) your local Wispr Flow history and dictionary. It refreshes automatically every few dictations; pin or dismiss any learned term on the **Dictionary** page.
- **Text Ready When You Stop Talking:** Finished phrases are transcribed and polished in the background *while you're still speaking* (cut at natural pauses), so only the last few seconds remain when you release the hotkey. Short phrases skip the LLM pass entirely.
- **Never Lose a Dictation:** If you click away while WhisperLM is finishing, it re-focuses the window you started in before pasting; if that window is gone, the text stays on your clipboard with a “press Ctrl+V” hint.
- **Follows Your Monitor:** The floating pill moves to whichever display you're working on.
- **Automatic Meeting Detection & Dual-Stream Capture:** Detects Google Meet, Zoom, Microsoft Teams, Discord, WhatsApp, Webex, and Slack calls automatically, recording both your microphone and system audio via WASAPI loopback.
- **Multi-Speaker Attribution & Local Summaries:** Separates `You` vs remote speakers (`Speaker 1`, `Speaker 2`, ...) and summarizes full transcripts locally into structured **Overview**, **Key Points**, **Decisions**, and **Action Items** via `Qwen3-4B-Instruct-2507`.
- **100% Local History + Seamless BYO Cloud Backup:** Everything—audio capture, speech recognition, AI formatting, and time-organized archives (`Today`, `This Week`, `This Month`, `All`)—stays private on your machine (`%APPDATA%\WhisperLM`) and automatically mirrors conflict-free to your own **Google Drive**, **OneDrive**, **Dropbox**, **Firebase**, or **GitHub Private Gist** with zero WhisperLM accounts required.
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
