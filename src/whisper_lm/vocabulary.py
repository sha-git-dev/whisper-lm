"""Automatic personal dictionary learned from past dictations, corrections, and Wispr Flow history.

The learner looks for words Whisper is most likely to get wrong without help: proper names,
product names, acronyms, CamelCase / dotted / digit-bearing tech terms, and words that the
cleanup step or the user corrected. Everything runs locally and read-only on the sources.
"""

from __future__ import annotations

from collections import Counter
from dataclasses import dataclass, field
import os
from pathlib import Path
import re
import sqlite3
from typing import Iterable

# Tokens: words with inner apostrophes, dots (llama.cpp), dashes, digits.
_TOKEN_RE = re.compile(r"[A-Za-z][A-Za-z0-9]*(?:[.'’\-][A-Za-z0-9]+)*")
_SENTENCE_SPLIT_RE = re.compile(r"(?<=[.!?…])\s+|\n+")
_ACRONYM_RE = re.compile(r"^[A-Z]{2,6}s?$")
_CAMEL_RE = re.compile(r"^[A-Za-z]*[a-z][A-Z][A-Za-z0-9]*$|^[A-Z]{2,}[a-z][A-Za-z0-9]*$")
_TECH_RE = re.compile(r"[0-9]|\.[A-Za-z]")
_HAS_ARABIC_RE = re.compile(r"[؀-ۿ]")

# Capitalized words that are almost always ordinary English, sentence fillers, or pronouns.
_COMMON_CAPITALIZED = {
    "i", "i'm", "i'll", "i've", "i'd", "ok", "okay", "oh", "yeah", "yes", "no", "hey", "hi",
    "hello", "so", "and", "but", "the", "a", "an", "it", "this", "that", "like", "um", "uh",
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
    "january", "february", "march", "april", "may", "june", "july", "august", "september",
    "october", "november", "december", "mr", "mrs", "ms", "dr", "english", "god",
}
_COMMON_ACRONYMS = {"OK", "AM", "PM", "TV", "US", "UK", "ID", "IT", "OR", "AND", "THE", "ASAP", "LOL", "OMG"}

DEFAULT_AUTO_LIMIT = 60


@dataclass
class LearningCorpus:
    """Texts and (before, after) correction pairs gathered from all available sources."""

    texts: list[str] = field(default_factory=list)
    corrections: list[tuple[str, str]] = field(default_factory=list)
    seed_terms: list[str] = field(default_factory=list)


def _norm(term: str) -> str:
    return term.strip().lower()


def _sentence_tokens(text: str) -> Iterable[list[str]]:
    for sentence in _SENTENCE_SPLIT_RE.split(text or ""):
        tokens = _TOKEN_RE.findall(sentence)
        if tokens:
            yield tokens


def _is_distinctive(token: str, *, sentence_start: bool) -> bool:
    """Whether a token looks like a name / acronym / tech term worth biasing Whisper toward."""
    low = token.lower()
    if low in _COMMON_CAPITALIZED or len(token) < 2:
        return False
    if _ACRONYM_RE.match(token):
        return token.rstrip("s") not in _COMMON_ACRONYMS
    if _CAMEL_RE.match(token) or _TECH_RE.search(token):
        return True
    if token[0].isupper() and not sentence_start:
        return True
    return False


def extract_candidates(texts: Iterable[str]) -> tuple[Counter[str], Counter[str]]:
    """Count distinctive single tokens and multi-word capitalized phrases across *texts*.

    Returns ``(candidates, lowercase_counts)`` where ``lowercase_counts`` counts every token in
    lowercase so that words commonly written in lowercase can be filtered out later.
    """
    candidates: Counter[str] = Counter()
    lowercase_counts: Counter[str] = Counter()
    for text in texts:
        for tokens in _sentence_tokens(text):
            run: list[str] = []
            for idx, tok in enumerate(tokens):
                if tok.islower():
                    lowercase_counts[tok] += 1
                distinctive = _is_distinctive(tok, sentence_start=(idx == 0))
                if distinctive:
                    candidates[tok] += 1
                # Multi-word proper names like "Wispr Flow" or "Google Drive".
                capital = tok[0].isupper() and tok.lower() not in _COMMON_CAPITALIZED and (idx > 0 or distinctive)
                if capital:
                    run.append(tok)
                else:
                    if 2 <= len(run) <= 3:
                        candidates[" ".join(run)] += 1
                    run = []
            if 2 <= len(run) <= 3:
                candidates[" ".join(run)] += 1
    return candidates, lowercase_counts


def extract_corrections(pairs: Iterable[tuple[str, str]]) -> Counter[str]:
    """Find tokens that appear in the corrected text but not in the original (learned fixes)."""
    learned: Counter[str] = Counter()
    for before, after in pairs:
        if not after or not before or before == after:
            continue
        before_tokens = {t.lower() for t in _TOKEN_RE.findall(before)}
        before_exact = set(_TOKEN_RE.findall(before))
        for tokens in _sentence_tokens(after):
            for idx, tok in enumerate(tokens):
                if tok in before_exact:
                    continue
                strong = bool(_ACRONYM_RE.match(tok) or _CAMEL_RE.match(tok) or _TECH_RE.search(tok))
                if tok.lower() in before_tokens:
                    # Re-cased word: only a deliberate spelling (github -> GitHub, api -> API) counts,
                    # never a plain sentence-start capital (something -> Something).
                    if tok.lower() not in _COMMON_CAPITALIZED and (
                        strong or _is_distinctive(tok, sentence_start=(idx == 0))
                    ):
                        learned[tok] += 1
                elif strong or _is_distinctive(tok, sentence_start=(idx == 0)):
                    learned[tok] += 1
    return learned


def build_auto_dictionary(
    corpus: LearningCorpus,
    *,
    manual_terms: Iterable[str] = (),
    dismissed: Iterable[str] = (),
    limit: int = DEFAULT_AUTO_LIMIT,
    min_count: int = 2,
) -> list[str]:
    """Rank learned terms by usefulness and return the top *limit* (excluding manual/dismissed)."""
    candidates, lowercase_counts = extract_candidates(corpus.texts)
    corrections = extract_corrections(corpus.corrections)

    skip = {_norm(t) for t in manual_terms} | {_norm(t) for t in dismissed}
    scores: dict[str, float] = {}
    display: dict[str, str] = {}
    counts: Counter[str] = Counter()

    def _consider(term: str, score: float, count: int) -> None:
        key = _norm(term)
        if not key or key in skip or _HAS_ARABIC_RE.search(term):
            return
        counts[key] += count
        if score > scores.get(key, -1.0):
            display[key] = term
        scores[key] = scores.get(key, 0.0) + score

    for term, count in candidates.items():
        words = term.split()
        lower_uses = sum(lowercase_counts.get(w.lower(), 0) for w in words) / max(1, len(words))
        # Ordinary words that just happen to be capitalized sometimes are mostly written lowercase.
        if len(words) == 1 and not (_ACRONYM_RE.match(term) or _CAMEL_RE.match(term) or _TECH_RE.search(term)):
            if lower_uses >= count:
                continue
        if count < min_count:
            continue
        weight = 1.0
        if _CAMEL_RE.match(term) or _TECH_RE.search(term):
            weight = 1.6
        elif len(words) > 1:
            weight = 1.3
        _consider(term, count * weight, count)

    for term, count in corrections.items():
        strong = bool(_ACRONYM_RE.match(term) or _CAMEL_RE.match(term) or _TECH_RE.search(term))
        seen_capitalized = candidates.get(term, 0)
        # A plain capitalized word must also be used as a name elsewhere, not mostly in lowercase.
        if not strong and (seen_capitalized < 2 or lowercase_counts.get(term.lower(), 0) >= seen_capitalized + count):
            continue
        # Corrections are strong evidence: one is enough.
        _consider(term, 3.0 * count + 2.0, count)

    for term in corpus.seed_terms:
        _consider(term.strip(), 4.0, 1)

    # Collapse plural acronyms (APIs -> API) when the singular is present.
    for key in list(scores):
        if key.endswith("s") and key[:-1] in scores and _ACRONYM_RE.match(display[key]):
            scores[key[:-1]] += scores.pop(key)

    # Drop single words that (almost) only occur inside a learned phrase ("Flow" in "Wispr Flow").
    phrases = [k for k in scores if " " in k]
    for key in [k for k in scores if " " not in k]:
        inside = sum(counts[p] for p in phrases if key in p.split())
        if inside and counts[key] <= inside * 1.25 and key not in {_norm(t) for t in corpus.seed_terms}:
            scores.pop(key)

    ranked = sorted(scores, key=lambda k: (-scores[k], display[k].lower()))
    return [display[k] for k in ranked[: max(0, limit)]]


def default_wispr_flow_db() -> Path | None:
    """Return the Wispr Flow local database path if Wispr Flow is installed for this user."""
    appdata = os.environ.get("APPDATA")
    if not appdata:
        return None
    path = Path(appdata) / "Wispr Flow" / "flow.sqlite"
    return path if path.exists() else None


def load_wispr_flow_corpus(db_path: Path | None = None, max_rows: int = 20000) -> LearningCorpus:
    """Read Wispr Flow history and dictionary (read-only). Missing/locked DB yields an empty corpus."""
    corpus = LearningCorpus()
    path = db_path if db_path is not None else default_wispr_flow_db()
    if path is None or not path.exists():
        return corpus
    try:
        con = sqlite3.connect(f"file:{path.as_posix()}?mode=ro", uri=True, timeout=2.0)
    except sqlite3.Error:
        return corpus
    try:
        cols = {row[1] for row in con.execute("PRAGMA table_info(History)")}
        wanted = [c for c in ("asrText", "formattedText", "editedText") if c in cols]
        if wanted:
            sql = f"SELECT {', '.join(wanted)} FROM History ORDER BY timestamp DESC LIMIT ?"
            for row in con.execute(sql, (max_rows,)):
                values = dict(zip(wanted, row))
                asr = (values.get("asrText") or "").strip()
                formatted = (values.get("formattedText") or "").strip()
                edited = (values.get("editedText") or "").strip()
                final = edited or formatted or asr
                if final:
                    corpus.texts.append(final)
                if asr and formatted and asr != formatted:
                    corpus.corrections.append((asr, formatted))
                if edited and edited != (formatted or asr):
                    corpus.corrections.append((formatted or asr, edited))
        dict_cols = {row[1] for row in con.execute("PRAGMA table_info(Dictionary)")}
        if "phrase" in dict_cols:
            where = "WHERE isDeleted = 0" if "isDeleted" in dict_cols else ""
            for (phrase,) in con.execute(f"SELECT phrase FROM Dictionary {where}"):
                if phrase and str(phrase).strip():
                    corpus.seed_terms.append(str(phrase).strip())
    except sqlite3.Error:
        pass
    finally:
        con.close()
    return corpus


def corpus_from_history(entries: Iterable[object]) -> LearningCorpus:
    """Build a corpus from WhisperLM ``HistoryEntry`` objects (raw vs cleaned = corrections)."""
    corpus = LearningCorpus()
    for entry in entries:
        raw = str(getattr(entry, "raw_text", "") or "").strip()
        cleaned = str(getattr(entry, "cleaned_text", "") or "").strip()
        final = cleaned or raw
        if final:
            corpus.texts.append(final)
        if raw and cleaned and raw != cleaned:
            corpus.corrections.append((raw, cleaned))
    return corpus


def merge_corpora(*corpora: LearningCorpus) -> LearningCorpus:
    merged = LearningCorpus()
    for c in corpora:
        merged.texts.extend(c.texts)
        merged.corrections.extend(c.corrections)
        merged.seed_terms.extend(c.seed_terms)
    return merged
