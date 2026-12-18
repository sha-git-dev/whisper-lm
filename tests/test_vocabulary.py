"""Tests for the automatic personal dictionary learner."""

from pathlib import Path
import sqlite3

from whisper_lm.config import AppConfig
from whisper_lm.history import HistoryEntry
from whisper_lm.vocabulary import (
    LearningCorpus,
    build_auto_dictionary,
    corpus_from_history,
    load_wispr_flow_corpus,
    merge_corpora,
)


def _corpus(*texts: str, corrections=(), seeds=()) -> LearningCorpus:
    return LearningCorpus(texts=list(texts), corrections=list(corrections), seed_terms=list(seeds))


def test_learns_names_acronyms_and_tech_terms() -> None:
    corpus = _corpus(
        "I pushed the build to GitHub and asked Kareem to review the PR.",
        "Kareem said the Qwen3 model runs fine on Vulkan with llama.cpp.",
        "Then I opened GitHub again and checked the PR with Kareem.",
        "The Qwen3 test passed on Vulkan after the llama.cpp update.",
    )
    terms = build_auto_dictionary(corpus)
    for expected in ("GitHub", "Kareem", "PR", "Qwen3", "Vulkan", "llama.cpp"):
        assert expected in terms


def test_ignores_sentence_start_capitals_and_common_words() -> None:
    corpus = _corpus(
        "Something happened today. Something else happened later.",
        "Okay so I think this is fine. Okay let's go.",
        "I said I'm fine and I'll be there Monday.",
    )
    terms = build_auto_dictionary(corpus)
    assert "Something" not in terms
    assert "Okay" not in terms
    assert "I'm" not in terms
    assert "Monday" not in terms


def test_learns_multiword_names_and_drops_their_fragments() -> None:
    corpus = _corpus(
        "I compared it with Wispr Flow yesterday.",
        "Honestly Wispr Flow feels smoother.",
        "Let me back up to Google Drive and then Google Drive again.",
    )
    terms = build_auto_dictionary(corpus)
    assert "Wispr Flow" in terms
    assert "Google Drive" in terms
    assert "Flow" not in terms


def test_corrections_count_with_a_single_occurrence() -> None:
    corpus = _corpus(
        "push it to github",
        corrections=[("push it to github and call the api", "Push it to GitHub and call the API.")],
    )
    terms = build_auto_dictionary(corpus)
    assert "GitHub" in terms
    assert "API" in terms


def test_sentence_start_recasing_is_not_a_correction() -> None:
    corpus = _corpus(corrections=[("so something broke", "So. Something broke.")] * 3)
    assert "Something" not in build_auto_dictionary(corpus)


def test_manual_and_dismissed_terms_are_excluded() -> None:
    corpus = _corpus("Kareem and Zaid met Kareem and Zaid again at Kareem's place.")
    terms = build_auto_dictionary(corpus, manual_terms=["Kareem"], dismissed=["zaid"])
    assert "Kareem" not in terms
    assert "Zaid" not in terms


def test_history_entries_feed_texts_and_corrections() -> None:
    entries = [
        HistoryEntry(timestamp="10:00:00", app_name="", raw_text="ship it to firebase",
                     cleaned_text="Ship it to Firebase.", detected_language="en"),
    ]
    corpus = corpus_from_history(entries)
    assert corpus.texts == ["Ship it to Firebase."]
    assert corpus.corrections == [("ship it to firebase", "Ship it to Firebase.")]


def test_reads_wispr_flow_database_read_only(tmp_path: Path) -> None:
    db = tmp_path / "flow.sqlite"
    con = sqlite3.connect(db)
    con.execute("CREATE TABLE History (asrText TEXT, formattedText TEXT, editedText TEXT, timestamp TEXT)")
    con.execute("CREATE TABLE Dictionary (phrase TEXT, isDeleted INTEGER)")
    con.execute("INSERT INTO History VALUES ('talk to nadia on figma', 'Talk to Nadia on Figma.', NULL, '1')")
    con.execute("INSERT INTO Dictionary VALUES ('Gaziantep', 0), ('Removed', 1)")
    con.commit()
    con.close()

    corpus = load_wispr_flow_corpus(db)
    assert corpus.texts == ["Talk to Nadia on Figma."]
    assert corpus.seed_terms == ["Gaziantep"]
    terms = build_auto_dictionary(merge_corpora(corpus, _corpus("I sent Nadia the Figma file.")))
    assert "Gaziantep" in terms and "Figma" in terms and "Nadia" in terms


def test_missing_wispr_flow_database_is_empty(tmp_path: Path) -> None:
    corpus = load_wispr_flow_corpus(tmp_path / "nope.sqlite")
    assert corpus.texts == [] and corpus.seed_terms == []


def test_config_merges_manual_and_learned_terms_into_prompt() -> None:
    cfg = AppConfig(
        whisper_language="en",
        custom_dictionary=["WhisperLM"],
        auto_dictionary=["Kareem", "whisperlm", "Zaid"],
        auto_dictionary_dismissed=["zaid"],
    )
    assert cfg.dictionary_terms() == ["WhisperLM", "Kareem"]
    assert "Kareem" in cfg.build_whisper_prompt()
    cfg.auto_dictionary_enabled = False
    assert cfg.dictionary_terms() == ["WhisperLM"]


def test_whisper_prompt_carries_previous_chunk_text() -> None:
    cfg = AppConfig(whisper_language="en")
    prompt = cfg.build_whisper_prompt("we were talking about the release")
    assert prompt.endswith("we were talking about the release")
