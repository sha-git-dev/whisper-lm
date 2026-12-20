# Third-party notices

WhisperLM's own code is under the [MIT License](LICENSE). It is built on the work below, which
keeps its own licenses.

## Shipped with the Windows app

| Component | What it does here | License |
| --- | --- | --- |
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | Speech recognition engine | MIT |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) | Runs the clean-up and summary model | MIT |
| [LLVM OpenMP](https://openmp.llvm.org/) (`libomp.dll`) | Used by llama.cpp | Apache-2.0 with LLVM exception |
| [SDL2](https://www.libsdl.org/) (`SDL2.dll`) | Used by the whisper.cpp tools | Zlib |
| [Silero VAD](https://github.com/snakers4/silero-vad) | Detects speech and silence | MIT |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | Runs Silero VAD | MIT |
| [Qt 6 and PySide6](https://www.qt.io/qt-for-python) | Interface, audio and video | LGPL-3.0 |
| [python-sounddevice](https://github.com/spatialaudio/python-sounddevice) and [PortAudio](http://www.portaudio.com/) | Microphone and playback | MIT |
| [PyAudioWPatch](https://github.com/s0d3s/PyAudioWPatch) | Records system audio | Apache-2.0 |
| [NumPy](https://numpy.org/) | Audio processing | BSD-3-Clause |
| [HTTPX](https://www.python-httpx.org/), httpcore, idna | Talks to the local engines, checks for updates | BSD-3-Clause |
| h11, anyio | Used by HTTPX | MIT |
| [certifi](https://github.com/certifi/python-certifi) | Certificate list | MPL-2.0 |
| [Segno](https://github.com/heuer/segno/) | QR codes on the About page | BSD-3-Clause |
| [Python](https://www.python.org/) | Runtime | PSF-2.0 |

Qt is loaded as separate, replaceable library files inside `_internal\PySide6`, as the LGPL asks.
Its source code is available from [qt.io](https://download.qt.io/) and the license text from
[gnu.org](https://www.gnu.org/licenses/lgpl-3.0.html).

## Downloaded on first launch

| Model | License |
| --- | --- |
| [OpenAI Whisper large-v3-turbo](https://huggingface.co/openai/whisper-large-v3-turbo) | MIT |
| [Qwen3-4B-Instruct-2507](https://huggingface.co/Qwen/Qwen3-4B-Instruct-2507) | Apache-2.0 |

## Desktop interface

The desktop interface uses Lucide icons and the Baloo Bhaijaan 2, Figtree, Geist and Newsreader font families. The bundled font files contain selected weights. The original copyright notices and license texts are included in whisper_lm/hub/fonts alongside the fonts.
