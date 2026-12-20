import { useMemo, useState } from "react";
import {
  ArrowRight,
  Copy,
  Mic,
  Search,
  Square,
  Trash2,
  Upload,
} from "lucide-react";
import { Note, StagedInfo, clock } from "./api";

export type TimeRange = "all" | "today" | "week" | "month" | "older";

const RANGES: Array<{ value: TimeRange; label: string }> = [
  { value: "all", label: "All" },
  { value: "today", label: "Today" },
  { value: "week", label: "This week" },
  { value: "month", label: "This month" },
  { value: "older", label: "Older" },
];

const ACTIVITY_DAYS = 30;

function countWords(text: string): number {
  const trimmed = text.trim();
  return trimmed ? trimmed.split(/\s+/).length : 0;
}

function fmtNum(n: number): string {
  return n.toLocaleString("en-US");
}

function plural(n: number, one: string, many?: string): string {
  return n === 1 ? one : many || one + "s";
}

function startOfDay(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate());
}

function isoDay(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function dayDiff(a: Date, b: Date): number {
  const ms = startOfDay(a).getTime() - startOfDay(b).getTime();
  return Math.round(ms / 86_400_000);
}

function friendlyDay(d: Date, today: Date): string {
  const gap = dayDiff(today, d);
  if (gap === 0) return "Today";
  if (gap === 1) return "Yesterday";
  const base = d.toLocaleDateString("en-US", {
    weekday: "short",
    day: "numeric",
    month: "short",
  });
  return d.getFullYear() === today.getFullYear()
    ? base
    : `${base} ${d.getFullYear()}`;
}

function dateBucket(ts: number, today: Date): string {
  const d = new Date(ts);
  const gap = dayDiff(today, d);
  if (gap <= 0) return "Today";
  if (gap === 1) return "Yesterday";
  if (gap <= 6) return "Earlier This Week";
  if (d.getFullYear() === today.getFullYear() && d.getMonth() === today.getMonth()) {
    return "Earlier This Month";
  }
  return d.toLocaleDateString("en-US", { month: "long", year: "numeric" });
}

function matchesRange(ts: number, range: TimeRange, today: Date): boolean {
  if (range === "all") return true;
  const gap = dayDiff(today, new Date(ts));
  if (range === "today") return gap <= 0;
  if (range === "week") return gap <= 6;
  if (range === "month") return gap <= 30;
  if (range === "older") return gap >= 30;
  return true;
}

function rowWhen(ts: number, today: Date): string {
  const d = new Date(ts);
  const time = d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  const gap = dayDiff(today, d);
  return gap <= 1 ? time : `${friendlyDay(d, today)}, ${time}`;
}

function displayBidi(text: string): string {
  const arabic = (text.match(/[\u0600-\u06FF\u0750-\u077F\uFB50-\uFDFF\uFE70-\uFEFF]/g) || []).length;
  const latin = (text.match(/[A-Za-z]/g) || []).length;
  return arabic && latin > arabic ? `\u200e${text}` : text;
}

type DayPoint = {
  key: string;
  day: string;
  words: number;
  share: number;
};

function KeyCaps({ keys }: { keys: string[] }) {
  return (
    <span className="keycaps" aria-label={keys.join(" + ")}>
      {keys.map((k, i) => (
        <span key={k + i} className="keycap-part">
          {i > 0 && <span className="keycap-plus">+</span>}
          <kbd>{k}</kbd>
        </span>
      ))}
    </span>
  );
}

function DaysChart({
  days,
  labels = true,
}: {
  days: DayPoint[];
  labels?: boolean;
}) {
  const [hovered, setHovered] = useState<DayPoint | null>(null);
  return (
    <div
      className="days-chart"
      role="img"
      aria-label={`Words per day, last ${days.length} days`}
      onMouseLeave={() => setHovered(null)}
    >
      {hovered && (
        <div className="days-tip">
          <strong>{hovered.day}:</strong> {fmtNum(hovered.words)}{" "}
          {plural(hovered.words, "word")}
        </div>
      )}
      <div className="days-bars">
        {days.map((d) => (
          <div
            key={d.key}
            className="days-slot"
            title={`${d.day}: ${fmtNum(d.words)} ${plural(d.words, "word")}`}
            onMouseEnter={() => setHovered(d)}
          >
            <i
              className={d.words > 0 ? "has-words" : ""}
              style={{
                height:
                  d.words > 0 ? `${Math.max(10, Math.round(d.share * 100))}%` : "2px",
              }}
            />
          </div>
        ))}
      </div>
      <div className="days-axis" />
      {labels && (
        <div className="days-labels">
          <span>{days[0]?.day || ""}</span>
          <span>Today</span>
        </div>
      )}
    </div>
  );
}

function ComicBurst({ words }: { words: number }) {
  // 16-point comic starburst SVG behind the running word total
  const pts: string[] = [];
  for (let i = 0; i < 32; i++) {
    const r = i % 2 === 0 ? 88 : 66;
    const ang = (i * Math.PI) / 16 - Math.PI / 2;
    pts.push(`${(105 + r * Math.cos(ang)).toFixed(1)},${(86 + r * 0.78 * Math.sin(ang)).toFixed(1)}`);
  }
  return (
    <div className="comic-burst" aria-label={`${fmtNum(words)} ${plural(words, "word")}`}>
      <svg viewBox="0 0 210 172" aria-hidden="true">
        <polygon points={pts.join(" ")} transform="translate(4,4)" fill="#1b1503" />
        <polygon
          points={pts.join(" ")}
          fill="#ff5a3c"
          stroke="#1b1503"
          strokeWidth="3"
          strokeLinejoin="round"
        />
      </svg>
      <div className="comic-burst-text">
        <strong>{fmtNum(words)}</strong>
        <span>{plural(words, "word")}!</span>
      </div>
    </div>
  );
}

export type HomeProps = {
  theme: string;
  notes: Note[];
  hotkeyKeys: string[];
  recording: boolean;
  busy: string;
  pending: StagedInfo | null;
  elapsed: number;
  level: number[];
  ready: boolean;
  cloud: boolean;
  activeProvider: string;
  activeModelLabel: string;
  maxHostedSecs: number;
  query: string;
  onQueryChange: (q: string) => void;
  onCopy: (text: string) => void;
  onDelete: (id: string) => void;
  onToggleDictate: () => void;
  onImportWav: () => void;
  onConfirmUpload: () => void;
  onDiscard: () => void;
  onOpenSettings: () => void;
  modelDisplayName: (modelId: string) => string;
};

export function Home(props: HomeProps) {
  const {
    theme,
    notes,
    hotkeyKeys,
    recording,
    busy,
    pending,
    elapsed,
    level,
    ready,
    cloud,
    activeProvider,
    activeModelLabel,
    maxHostedSecs,
    query,
    onQueryChange,
    onCopy,
    onDelete,
    onToggleDictate,
    onImportWav,
    onConfirmUpload,
    onDiscard,
    onOpenSettings,
    modelDisplayName,
  } = props;

  const [range, setRange] = useState<TimeRange>("all");
  const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>({});
  const [showRawIds, setShowRawIds] = useState<Record<string, boolean>>({});
  const [removeId, setRemoveId] = useState("");

  const today = useMemo(() => new Date(), []);

  const allDictations = useMemo(
    () => notes.filter((n) => !n.meeting),
    [notes],
  );

  // Word count, dictations, active days, "since <date>", and 30-day activity series
  const stats = useMemo(() => {
    let words = 0;
    const uniqueDays = new Set<string>();
    const perDay = new Map<string, number>();
    let earliest = Infinity;

    for (const n of allDictations) {
      const w = countWords(n.text);
      words += w;
      const d = new Date(n.date);
      const key = isoDay(d);
      uniqueDays.add(key);
      perDay.set(key, (perDay.get(key) || 0) + w);
      if (n.date < earliest) earliest = n.date;
    }

    let since = "";
    if (Number.isFinite(earliest)) {
      const first = new Date(earliest);
      const yr =
        first.getFullYear() === today.getFullYear() ? "" : ` ${first.getFullYear()}`;
      since = `${first.getDate()} ${first.toLocaleDateString("en-US", { month: "long" })}${yr}`;
    }

    const rawDays: Array<{ key: string; day: string; words: number }> = [];
    for (let back = ACTIVITY_DAYS - 1; back >= 0; back--) {
      const d = new Date(today.getFullYear(), today.getMonth(), today.getDate() - back);
      const key = isoDay(d);
      rawDays.push({
        key,
        day: friendlyDay(d, today),
        words: perDay.get(key) || 0,
      });
    }
    const maxDay = Math.max(1, ...rawDays.map((d) => d.words));
    const activity: DayPoint[] = rawDays.map((d) => ({
      ...d,
      share: d.words / maxDay,
    }));

    return {
      words,
      total: allDictations.length,
      days: uniqueDays.size,
      since,
      activity,
    };
  }, [allDictations, today]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return allDictations.filter((n) => {
      if (!matchesRange(n.date, range, today)) return false;
      if (!q) return true;
      const bucket = dateBucket(n.date, today).toLowerCase();
      return (
        n.text.toLowerCase().includes(q) ||
        (n.raw || "").toLowerCase().includes(q) ||
        (n.app || "").toLowerCase().includes(q) ||
        bucket.includes(q)
      );
    });
  }, [allDictations, query, range, today]);

  const grouped = useMemo(() => {
    const groups: Array<{ bucket: string; items: Note[] }> = [];
    for (const item of filtered) {
      const b = dateBucket(item.date, today);
      const last = groups[groups.length - 1];
      if (last && last.bucket === b) {
        last.items.push(item);
      } else {
        groups.push({ bucket: b, items: [item] });
      }
    }
    return groups;
  }, [filtered, today]);

  const some = stats.total > 0;
  const tapLine = "Double-tap to keep listening, tap once more to stop.";
  const howToKeys = hotkeyKeys.length ? hotkeyKeys : ["Ctrl", "Win"];

  return (
    <div className="home-root">
      {/* ====================================================================
          HOME HEAD — Theme-Specific Hero & Word Count Stats (HomeHead.qml)
         ==================================================================== */}
      {theme === "Paper" ? (
        <div className="home-head home-head-paper">
          <h1 className="paper-headline">
            {some
              ? `You’ve said ${fmtNum(stats.words)} ${plural(stats.words, "word")}${stats.since ? ` since ${stats.since}` : ""}.`
              : "Nothing said yet."}
          </h1>
          <div className="paper-subline">
            {some && (
              <span>
                {fmtNum(stats.total)} {plural(stats.total, "dictation")} on{" "}
                {stats.days} {plural(stats.days, "day")}.
              </span>
            )}
            <span className="howto-inline">
              Hold <KeyCaps keys={howToKeys} /> and talk
              {some ? " to add to them." : "."}
            </span>
          </div>
          {some && <DaysChart days={stats.activity} labels />}
        </div>
      ) : theme === "Glass" ? (
        <div className="home-head home-head-glass">
          <div className="howto-hero">
            <span>Hold</span>
            <KeyCaps keys={howToKeys} />
            <span>and talk</span>
          </div>
          <p className="tap-line">{tapLine}</p>
          {some && (
            <div className="glass-stats-grid">
              <section className="glass-big-card">
                <div className="glass-big-num">{fmtNum(stats.words)}</div>
                <small>
                  {plural(stats.words, "word")}
                  {stats.since ? ` since ${stats.since}` : ""}
                </small>
                <DaysChart days={stats.activity} labels={false} />
              </section>
              <div className="glass-side-cards">
                <section className="glass-mini-card">
                  <strong>{fmtNum(stats.total)}</strong>
                  <small>{plural(stats.total, "dictation")}</small>
                </section>
                <section className="glass-mini-card">
                  <strong>{fmtNum(stats.days)}</strong>
                  <small>{stats.days === 1 ? "day used" : "days used"}</small>
                </section>
              </div>
            </div>
          )}
        </div>
      ) : theme === "Comic" ? (
        <div className="home-head home-head-comic">
          <div className="comic-head-main">
            <div className="howto-hero">
              <span>Hold</span>
              <KeyCaps keys={howToKeys} />
              <span>and talk</span>
            </div>
            <p className="tap-line">{tapLine}</p>
            {some && <DaysChart days={stats.activity} labels />}
          </div>
          {some && <ComicBurst words={stats.words} />}
        </div>
      ) : (
        /* Midnight (default strip) */
        <div className="home-head home-head-midnight">
          <div className="howto-hero">
            <span>Hold</span>
            <KeyCaps keys={howToKeys} />
            <span>and talk</span>
          </div>
          <p className="tap-line">{tapLine}</p>
          {some && (
            <section className="midnight-strip">
              <div className="strip-numbers">
                <div>
                  <strong>{fmtNum(stats.words)}</strong>
                  <small>{plural(stats.words, "word")}</small>
                </div>
                <div>
                  <strong>{fmtNum(stats.total)}</strong>
                  <small>{plural(stats.total, "dictation")}</small>
                </div>
                <div>
                  <strong>{fmtNum(stats.days)}</strong>
                  <small>{plural(stats.days, "day")}</small>
                </div>
              </div>
              <div className="strip-chart">
                <DaysChart days={stats.activity} labels={false} />
              </div>
            </section>
          )}
        </div>
      )}

      {/* ====================================================================
          LIVE CAPTURE / QUICK DICTATION BAR
         ==================================================================== */}
      <section className={`studio home-studio ${recording || pending || busy ? "expanded" : "compact"}`}>
        {(recording || pending || busy) && (
          <div className="row">
            <span className="eyebrow">
              {recording ? "Listening" : busy || "Clip ready"}
            </span>
            <span className="timer">{clock(pending?.seconds || elapsed)}</span>
          </div>
        )}

        {recording && (
          <div className="wave">
            {level.map((v, i) => (
              <b key={i} style={{ height: Math.min(100, 8 + v * 300) + "%" }} />
            ))}
          </div>
        )}

        {pending && cloud && (
          <p>
            {pending.seconds > maxHostedSecs
              ? `This clip exceeds the hosted size limit for ${activeProvider}. Switch to a local model in Settings to transcribe it offline.`
              : `Send this clip to ${activeModelLabel}? Audio leaves this device and provider charges may apply.`}
          </p>
        )}

        <div className="actions">
          {busy ? (
            <strong role="status">{busy}…</strong>
          ) : pending ? (
            <>
              <button
                className="primary"
                disabled={!ready || (cloud && pending.seconds > maxHostedSecs)}
                onClick={onConfirmUpload}
              >
                {cloud ? `Send to ${activeProvider}` : "Retry locally"}
              </button>
              <button onClick={onDiscard}>Discard</button>
            </>
          ) : !ready ? (
            <button className="primary" onClick={onOpenSettings}>
              Set up transcription <ArrowRight />
            </button>
          ) : (
            <>
              <button
                className={recording ? "stop" : "primary"}
                onClick={onToggleDictate}
              >
                {recording ? (
                  <>
                    <Square /> Stop
                  </>
                ) : (
                  <>
                    <Mic /> Start dictation
                  </>
                )}
              </button>
              {!recording && (
                <button onClick={onImportWav}>
                  <Upload /> Import WAV
                </button>
              )}
              {!recording && (
                <small className="studio-hint">
                  Click any dictation below to copy it.
                </small>
              )}
            </>
          )}
        </div>
      </section>

      {/* ====================================================================
          SEARCH + TIME RANGE FILTERS (All | Today | This week | This month | Older)
         ==================================================================== */}
      {some && (
        <div className="row home-filter-bar">
          <label className="search home-search">
            <Search />
            <input
              aria-label="Search what you said"
              placeholder="Search what you said"
              value={query}
              onChange={(e) => onQueryChange(e.target.value)}
            />
          </label>
          <div className="seg-tabs" role="tablist" aria-label="Time filter">
            {RANGES.map((r) => (
              <button
                key={r.value}
                role="tab"
                aria-selected={range === r.value}
                onClick={() => setRange(r.value)}
              >
                {r.label}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* ====================================================================
          EMPTY STATE OR GROUPED DATE-BUCKET HISTORY
         ==================================================================== */}
      {!grouped.length ? (
        <div className="empty">
          <h3>
            {!some ? "What you say will show up here" : "Nothing matches"}
          </h3>
          <p>
            {!some
              ? `Click into any app, hold ${howToKeys.join(" + ")}, say a sentence and let go.`
              : 'Try another word, or switch the filter back to "All".'}
          </p>
        </div>
      ) : (
        <div className="home-feed">
          {grouped.map((group) => (
            <div key={group.bucket} className="bucket-group">
              <h2 className="bucket-heading">{group.bucket}</h2>
              <div className="bucket-list">
                {group.items.map((note, idx) => {
                  const showingRaw = !!showRawIds[note.id] && !!note.raw;
                  const bodyText = showingRaw ? note.raw! : note.text;
                  const longText =
                    bodyText.length > 260 || bodyText.split("\n").length > 5;
                  const isOpen = !!expandedIds[note.id];
                  const appLabel =
                    note.app ||
                    note.modelLabel ||
                    modelDisplayName(note.model);
                  const when = rowWhen(note.date, today);
                  const tintIndex =
                    [...appLabel].reduce((s, c) => s + c.charCodeAt(0), 0) % 5;

                  return (
                    <div
                      key={note.id}
                      className={`home-row tint-${tintIndex} ${idx % 2 ? "odd" : "even"}`}
                      onClick={() => onCopy(bodyText)}
                      role="button"
                      tabIndex={0}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") onCopy(bodyText);
                      }}
                    >
                      {/* Paper left time column */}
                      <div className="row-meta-left">
                        <span className="row-when">{when}</span>
                        <span className="row-app">{appLabel}</span>
                      </div>

                      {/* Comic corner sticker tag */}
                      <span className="comic-tag">
                        {appLabel}, {when}
                      </span>

                      <div className="row-body">
                        <div
                          className={`transcript home-transcript ${longText && !isOpen ? "clamped" : ""}`}
                          dir="auto"
                        >
                          {displayBidi(bodyText)}
                        </div>
                        {longText && (
                          <button
                            className="small-btn quiet-btn"
                            onClick={(e) => {
                              e.stopPropagation();
                              setExpandedIds((p) => ({
                                ...p,
                                [note.id]: !p[note.id],
                              }));
                            }}
                          >
                            {isOpen ? "Show less" : "Show all"}
                          </button>
                        )}
                        <div className="row-meta-inline">
                          {when} · {appLabel}
                        </div>
                        {removeId === note.id && (
                          <div
                            className="actions"
                            onClick={(e) => e.stopPropagation()}
                          >
                            <small>Delete this dictation?</small>
                            <button
                              className="small-btn"
                              onClick={() => setRemoveId("")}
                            >
                              Cancel
                            </button>
                            <button
                              className="stop small-btn"
                              onClick={() => {
                                onDelete(note.id);
                                setRemoveId("");
                              }}
                            >
                              Delete
                            </button>
                          </div>
                        )}
                      </div>

                      {/* Midnight right meta (hides on hover to reveal copy/actions) */}
                      <div className="row-meta-right">
                        <span className="row-when">{when}</span>
                        <span className="row-app">{appLabel}</span>
                      </div>

                      <div
                        className="row-actions"
                        onClick={(e) => e.stopPropagation()}
                      >
                        {note.raw && (
                          <button
                            className="small-btn"
                            onClick={() =>
                              setShowRawIds((prev) => ({
                                ...prev,
                                [note.id]: !prev[note.id],
                              }))
                            }
                          >
                            {showingRaw ? "Cleaned" : "Original"}
                          </button>
                        )}
                        <button
                          className="small-btn row-copy-btn"
                          title="Copy"
                          onClick={() => onCopy(bodyText)}
                        >
                          <Copy /> Copy
                        </button>
                        <button
                          className="icon-btn"
                          title="Delete"
                          disabled={recording || !!busy}
                          onClick={() => setRemoveId(note.id)}
                        >
                          <Trash2 />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
