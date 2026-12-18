"""Tests for live chunked dictation (transcribing finished phrases while still recording)."""

import threading
import time

import numpy as np

from whisper_lm.app import needs_llm_cleanup, tidy_short_text
from whisper_lm.streaming import LiveChunkTranscriber, find_pause_cut

SR = 16000


def _speech(seconds: float, amp: float = 0.2) -> np.ndarray:
    t = np.arange(int(SR * seconds)) / SR
    return (amp * np.sin(2 * np.pi * 220 * t)).astype(np.float32)


def _silence(seconds: float) -> np.ndarray:
    return np.full(int(SR * seconds), 0.0005, dtype=np.float32)


def test_finds_cut_in_middle_of_pause_after_min_chunk() -> None:
    audio = np.concatenate([_speech(2.0), _silence(0.6), _speech(4.0), _silence(0.8), _speech(1.0)])
    cut = find_pause_cut(audio, SR, min_chunk_s=5.0, pause_ms=450)
    assert cut is not None
    pause_start = int(SR * 6.6)
    pause_end = int(SR * 7.4)
    assert pause_start <= cut <= pause_end  # skips the early pause, cuts inside the later one


def test_no_cut_without_pause_or_when_too_short() -> None:
    assert find_pause_cut(_speech(8.0), SR, min_chunk_s=5.0, pause_ms=450) is None
    assert find_pause_cut(_speech(3.0), SR, min_chunk_s=5.0, pause_ms=450) is None


def test_forced_cut_for_very_long_unbroken_speech() -> None:
    audio = _speech(24.0)
    cut = find_pause_cut(audio, SR, min_chunk_s=5.0, pause_ms=450, force_after_s=22.0)
    assert cut is not None and cut > SR * 10


def test_live_transcriber_processes_chunks_and_leaves_tail() -> None:
    recording = np.concatenate([_speech(5.5), _silence(0.7), _speech(1.5)])
    calls: list[int] = []
    cleaned: list[str] = []

    def peek(start: int):
        return recording[start:], SR

    def transcribe(chunk: np.ndarray, previous: str) -> str:
        calls.append(chunk.size)
        return "First sentence."

    def clean(text: str) -> str:
        cleaned.append(text)
        return text.upper()

    live = LiveChunkTranscriber(
        peek=peek, transcribe=transcribe, clean=clean, to_16k=lambda a, r: a,
        min_chunk_s=5.0, pause_ms=450, poll_s=0.02,
    )
    live.start()
    deadline = time.monotonic() + 3.0
    while not calls and time.monotonic() < deadline:
        time.sleep(0.02)
    time.sleep(0.1)
    res = live.finish()

    assert len(calls) == 1
    assert res.raw_parts == ["First sentence."]
    assert res.cleaned_parts == ["FIRST SENTENCE."]
    assert res.pending_raw == ""
    assert int(SR * 5.5) < res.consumed_native < int(SR * 6.2)


def test_live_transcriber_keeps_unfinished_sentence_pending() -> None:
    recording = np.concatenate([_speech(5.5), _silence(0.7), _speech(1.0)])
    seen = threading.Event()

    def transcribe(chunk, previous):
        seen.set()
        return "and then we went to the"

    live = LiveChunkTranscriber(
        peek=lambda s: (recording[s:], SR), transcribe=transcribe, clean=lambda t: "SHOULD NOT RUN",
        to_16k=lambda a, r: a, min_chunk_s=5.0, pause_ms=450, poll_s=0.02,
    )
    live.start()
    seen.wait(3.0)
    time.sleep(0.05)
    res = live.finish()
    assert res.cleaned_parts == []
    assert res.pending_raw == "and then we went to the"


def test_failed_chunk_does_not_advance_so_final_pass_covers_it() -> None:
    recording = np.concatenate([_speech(5.5), _silence(0.7), _speech(1.0)])
    attempted = threading.Event()

    def transcribe(chunk, previous):
        attempted.set()
        raise RuntimeError("server busy")

    live = LiveChunkTranscriber(
        peek=lambda s: (recording[s:], SR), transcribe=transcribe, clean=lambda t: t,
        to_16k=lambda a, r: a, min_chunk_s=5.0, pause_ms=450, poll_s=0.02,
    )
    live.start()
    attempted.wait(3.0)
    res = live.finish()
    assert res.consumed_native == 0 and res.raw_parts == []


def test_short_clean_phrases_skip_llm() -> None:
    assert not needs_llm_cleanup("Sounds good, see you tomorrow.", arabic_enabled=False)
    assert needs_llm_cleanup("um sounds good see you", arabic_enabled=False)
    assert needs_llm_cleanup("sounds good", arabic_enabled=True)
    assert needs_llm_cleanup("one two three four five six seven eight nine", arabic_enabled=False)
    assert tidy_short_text(" sounds good.") == "Sounds good."
