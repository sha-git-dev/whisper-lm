"""Tests for LLM cleanup prompting and response parsing."""

from whisper_lm.cleanup import (
    restore_lost_punctuation,
    LlmCleanupClient,
    build_cleanup_system_prompt,
    extract_transcript_only,
    split_transcript_chunks,
)
from whisper_lm.config import AppConfig
from whisper_lm.injector import WindowContext


def test_extract_transcript_only_strips_wrapping_artifacts() -> None:
    assert extract_transcript_only('  "Hello world."  ') == "Hello world."
    assert extract_transcript_only("<transcript>Hi there</transcript>") == "Hi there"
    assert extract_transcript_only("```text\nCleaned text.\n```") == "Cleaned text."


def test_system_prompt_includes_context_and_mode() -> None:
    cfg_en = AppConfig(whisper_language="en", custom_dictionary=["إن شاء الله", "PySide6"])
    prompt_en = build_cleanup_system_prompt(cfg_en)
    assert "ENGLISH MODE" in prompt_en
    assert "PySide6" in prompt_en
    assert "إن شاء الله" not in prompt_en

    cfg = AppConfig(whisper_language="auto", arabic_output_mode="arabic_script", custom_dictionary=["إن شاء الله"])
    ctx = WindowContext(hwnd=1, app_name="Code.exe", window_title="notes.md")
    prompt = build_cleanup_system_prompt(cfg, ctx)

    assert "Code.exe" in prompt
    assert "notes.md" in prompt
    assert "إن شاء الله" in prompt
    assert "NEVER translate English words" in prompt
    assert "keep BOTH words" in prompt


def test_cleanup_falls_back_to_raw_when_server_unreachable() -> None:
    cfg = AppConfig(llama_port=59999, llm_timeout_seconds=0.3)
    client = LlmCleanupClient(cfg)
    try:
        assert client.clean("hello world") == "hello world"
        assert client.clean("   ...   ") == ""
    finally:
        client.close()


def test_split_transcript_chunks_respects_bound_and_cleans() -> None:
    p1 = "First paragraph about architecture. " * 25
    p2 = "Second paragraph about release dates. " * 25
    chunks = split_transcript_chunks(f"{p1}\n\n{p2}", max_chars=1100)
    assert len(chunks) == 2
    assert all(len(c) <= 1100 for c in chunks)

    cfg = AppConfig(llama_port=59999, llm_timeout_seconds=0.2)
    client = LlmCleanupClient(cfg)
    try:
        fallback = client.clean_meeting_transcript("Hello team.\n\nSecond point.", app_name="Zoom")
        assert fallback == "Hello team.\n\nSecond point."
    finally:
        client.close()


def test_clean_meeting_transcript_preserves_speaker_turns(monkeypatch) -> None:
    import httpx
    from whisper_lm.cleanup import LlmCleanupClient
    from whisper_lm.config import AppConfig

    raw = "[00:04] You: um let's ship it\n\n[00:12] Speaker 1: uh sounds good"

    def _fake_post(_self, _url, **_kwargs):
        class _Resp:
            def raise_for_status(self):
                pass

            def json(self):
                return {"choices": [{"message": {"content": "[00:04] You: Let's ship it.\n\n[00:12] Speaker 1: Sounds good."}}]}

        return _Resp()

    monkeypatch.setattr(httpx.Client, "post", _fake_post)
    client = LlmCleanupClient(AppConfig(llm_cleanup_enabled=True))
    cleaned = client.clean_meeting_transcript(raw, app_name="Zoom")
    assert "[00:04] You:" in cleaned
    assert "[00:12] Speaker 1:" in cleaned


def test_clean_meeting_transcript_falls_back_if_llm_drops_speakers(monkeypatch) -> None:
    import httpx
    from whisper_lm.cleanup import LlmCleanupClient
    from whisper_lm.config import AppConfig

    raw = "[00:04] You: let's ship it\n\n[00:12] Speaker 1: sounds good"

    def _fake_post(_self, _url, **_kwargs):
        class _Resp:
            def raise_for_status(self):
                pass

            def json(self):
                return {"choices": [{"message": {"content": "Let's ship it. Sounds good."}}]}

        return _Resp()

    monkeypatch.setattr(httpx.Client, "post", _fake_post)
    client = LlmCleanupClient(AppConfig(llm_cleanup_enabled=True))
    cleaned = client.clean_meeting_transcript(raw, app_name="Zoom")
    assert cleaned == raw


def test_summarize_meeting_transcript_single_and_map_reduce(monkeypatch) -> None:
    import httpx
    from whisper_lm.cleanup import LlmCleanupClient, format_clean_summary
    from whisper_lm.config import AppConfig

    assert format_clean_summary("<think>hmm</think>\n## Overview\n- Synced on v2.") == "Overview\n• Synced on v2."

    prompts_seen: list[str] = []

    def _fake_post(_self, _url, **kwargs):
        payload = kwargs["json"]
        prompts_seen.append(payload["messages"][0]["content"])
        content = payload["messages"][1]["content"]

        class _Resp:
            def raise_for_status(self):
                pass

            def json(self):
                if "Part 1:" in content:
                    return {"choices": [{"message": {"content": "## Overview\nMerged overview.\n\n## Action Items\n- [ ] You: Deploy"}}]}
                if "<segment " in content:
                    return {"choices": [{"message": {"content": "- Segment key point"}}]}
                return {"choices": [{"message": {"content": "<think>ok</think>\n## Overview\nQuick sync on release."}}]}

        return _Resp()

    monkeypatch.setattr(httpx.Client, "post", _fake_post)
    client = LlmCleanupClient(AppConfig())

    short_summary = client.summarize_meeting_transcript("[00:02] You: Release is ready.", title="Standup")
    assert short_summary == "Overview\nQuick sync on release."

    long_transcript = "\n\n".join(f"[{i:02d}:00] You: Point number {i} is " + ("word " * 120) for i in range(12))
    long_summary = client.summarize_meeting_transcript(long_transcript, title="Deep Dive")
    assert "Merged overview." in long_summary
    assert len(prompts_seen) >= 4


def test_restore_lost_punctuation_copies_marks_from_the_transcript() -> None:
    raw = "Hey, I'm running ten minutes late. Can you start without me?"
    assert restore_lost_punctuation(raw, "Hey I'm running ten minutes late can you start without me") == raw


def test_restore_lost_punctuation_skips_removed_fillers() -> None:
    raw = "Um, hey, I'm stuck in, uh, traffic. Can you feed the cat?"
    dropped = "hey I'm stuck in traffic can you feed the cat"
    assert restore_lost_punctuation(raw, dropped) == "Hey, I'm stuck in traffic. Can you feed the cat?"


def test_restore_lost_punctuation_handles_arabic_marks_and_line_breaks() -> None:
    raw = "[00:01] You: مرحبا عمر، كيف الحال؟\n\n[00:04] Speaker 1: Good, thanks. And you?"
    dropped = "[00:01] You: مرحبا عمر كيف الحال\n\n[00:04] Speaker 1: Good thanks and you"
    assert restore_lost_punctuation(raw, dropped) == raw


def test_restore_lost_punctuation_leaves_good_or_unpunctuated_text_alone() -> None:
    assert restore_lost_punctuation("Um, yes. I agree.", "Yes, I agree.") == "Yes, I agree."
    assert restore_lost_punctuation("open the door please", "Open the door please") == "Open the door please"
    # A reply about something else entirely has nothing to line up with, so it only gains the final mark.
    assert restore_lost_punctuation("See you at nine.", "Goodbye") == "Goodbye."


def test_clean_repairs_a_reply_that_dropped_all_punctuation(monkeypatch) -> None:
    client = LlmCleanupClient(AppConfig())
    monkeypatch.setattr(client, "_chat_completion", lambda **_k: "Hey I'm outside which door do I use")
    assert client.clean("Hey, I'm outside. Which door do I use?") == "Hey, I'm outside. Which door do I use?"
