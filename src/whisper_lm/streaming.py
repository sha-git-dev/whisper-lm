"""Live chunked dictation: transcribe and polish finished phrases while the user keeps talking.

When the user stops, only the last few seconds of audio still need transcription, so the text is
ready almost immediately instead of after a full-length transcription + LLM pass.
"""

from __future__ import annotations

from dataclasses import dataclass, field
import logging
import re
import threading
from typing import Callable

import numpy as np

_logger = logging.getLogger("whisper_lm")
_SENTENCE_END_RE = re.compile(r"[.!?؟…][\"')\]]*\s*$")


def find_pause_cut(
    audio: np.ndarray,
    sample_rate: int,
    *,
    min_chunk_s: float,
    pause_ms: int,
    end_guard_s: float = 0.3,
    force_after_s: float = 22.0,
) -> int | None:
    """Return a sample index in the middle of the first long pause after *min_chunk_s*, else None.

    A pause is a run of low-energy 20 ms frames at least *pause_ms* long, relative to the speech
    level of this audio. When no pause is found and the audio is longer than *force_after_s*, the
    quietest 300 ms window in the second half is used instead so a chunk never grows unbounded.
    """
    arr = np.asarray(audio, dtype=np.float32).reshape(-1)
    frame = max(1, int(sample_rate * 0.02))
    n_frames = arr.size // frame
    min_frames = int(min_chunk_s / 0.02)
    guard_frames = int(end_guard_s / 0.02)
    if n_frames < min_frames + guard_frames + 2:
        return None

    blocks = arr[: n_frames * frame].reshape(n_frames, frame)
    rms = np.sqrt(np.mean(blocks * blocks, axis=1) + 1e-12)
    speech_level = float(np.percentile(rms, 90))
    if speech_level < 0.004:
        return None  # nothing but room noise so far
    noise_floor = float(np.percentile(rms, 10))
    threshold = min(max(noise_floor * 2.2, speech_level * 0.12, 0.0025), speech_level * 0.35)
    quiet = rms < threshold
    need = max(3, int(pause_ms / 20))

    run_start = None
    last = n_frames - guard_frames
    for idx in range(min_frames, last):
        if quiet[idx]:
            if run_start is None:
                run_start = idx
            if idx - run_start + 1 >= need:
                # Extend to the end of this quiet run (bounded by the guard) and cut in its middle.
                end = idx
                while end + 1 < last and quiet[end + 1]:
                    end += 1
                return ((run_start + end + 1) // 2) * frame
        else:
            run_start = None

    if n_frames * 0.02 >= force_after_s:
        win = 15  # 300 ms
        lo = n_frames // 2
        hi = last - win
        if hi > lo:
            sums = np.convolve(rms, np.ones(win), mode="valid")
            best = lo + int(np.argmin(sums[lo:hi]))
            return (best + win // 2) * frame
    return None


@dataclass
class ChunkResult:
    raw_parts: list[str] = field(default_factory=list)
    cleaned_parts: list[str] = field(default_factory=list)
    pending_raw: str = ""
    consumed_native: int = 0


class LiveChunkTranscriber:
    """Background worker that peels finished phrases off a live recording and transcribes them.

    * ``peek(start)`` returns ``(native_audio_since_start, native_rate)`` from the recorder.
    * ``transcribe(audio_16k, previous_text)`` returns raw ASR text for one chunk.
    * ``clean(text)`` polishes a group of complete sentences (identity when cleanup is off).
    * ``to_16k(native_audio, native_rate)`` converts the chunk to the ASR sample rate.
    """

    def __init__(
        self,
        *,
        peek: Callable[[int], tuple[np.ndarray, int]],
        transcribe: Callable[[np.ndarray, str], str],
        clean: Callable[[str], str],
        to_16k: Callable[[np.ndarray, int], np.ndarray],
        min_chunk_s: float = 5.0,
        pause_ms: int = 450,
        poll_s: float = 0.3,
    ) -> None:
        self._peek = peek
        self._transcribe = transcribe
        self._clean = clean
        self._to_16k = to_16k
        self._min_chunk_s = min_chunk_s
        self._pause_ms = pause_ms
        self._poll_s = poll_s
        self._stop = threading.Event()
        self._result = ChunkResult()
        self._thread = threading.Thread(target=self._run, name="live-chunks", daemon=True)

    def start(self) -> None:
        self._thread.start()

    def finish(self, timeout: float = 30.0) -> ChunkResult:
        """Stop looking for new chunks, wait for the in-flight one, and return everything so far."""
        self._stop.set()
        if self._thread.is_alive():
            self._thread.join(timeout)
        return self._result

    def cancel(self) -> None:
        self._stop.set()

    def _run(self) -> None:
        res = self._result
        while not self._stop.wait(self._poll_s):
            try:
                audio, rate = self._peek(res.consumed_native)
            except Exception:
                return
            if audio.size < int(rate * self._min_chunk_s):
                continue
            cut = find_pause_cut(audio, rate, min_chunk_s=self._min_chunk_s, pause_ms=self._pause_ms)
            if cut is None or self._stop.is_set():
                continue
            chunk = audio[:cut]
            try:
                previous = " ".join(res.raw_parts)
                raw = self._transcribe(self._to_16k(chunk, rate), previous).strip()
            except Exception:
                _logger.exception("Live chunk transcription failed; the final pass will cover it")
                return
            # Only advance once the chunk is safely transcribed, so nothing can be dropped.
            res.consumed_native += cut
            if not raw:
                continue
            res.raw_parts.append(raw)
            res.pending_raw = f"{res.pending_raw} {raw}".strip()
            # Once stopped, leave pending text for the final pass so it is polished in one call.
            if not self._stop.is_set() and _SENTENCE_END_RE.search(res.pending_raw):
                try:
                    cleaned = self._clean(res.pending_raw)
                except Exception:
                    cleaned = res.pending_raw
                if cleaned:
                    res.cleaned_parts.append(cleaned)
                res.pending_raw = ""
