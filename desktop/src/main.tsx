import { useEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AudioLines,
  Home as HomeIcon,
  Mic,
  BookOpen,
  Settings2,
  Coffee,
  ChevronDown,
  Copy,
  Check,
  Trash2,
  Upload,
  ArrowRight,
  Download,
  Square,
  ShieldCheck,
  Cloud,
  Monitor,
  X,
  Search,
  Headphones,
  Plus,
  Play,
  Pause,
  RotateCcw,
  RotateCw,
  Sparkles,
  FolderOpen,
  Video,
  Cpu,
  Globe,
  RefreshCw,
  PanelBottom,
  Power,
} from "lucide-react";
import {
  CaptureTarget,
  EngineStatus,
  Hardware,
  Note,
  Permissions,
  StagedInfo,
  StartupStatus,
  TargetContext,
  UpdateInfo,
  clock,
  mb,
  gb,
  recommend,
  slowHere,
  suggestions,
  playChime,
  warmChime,
  within,
} from "./api";
import {
  CUSTOM_API_PRESETS,
  CleanupConfig,
  CleanupProvider,
  CustomApiConfig,
  CustomApiFormat,
  DEFAULT_CLEANUP_CONFIG,
  DEFAULT_CUSTOM_API,
  HOLD_HOTKEYS_LINUX,
  HOLD_HOTKEYS_MAC,
  HOLD_HOTKEYS_WIN,
  HOSTED_MODELS,
  TOGGLE_HOTKEYS_MAC,
  TOGGLE_HOTKEYS_WIN,
  hostedMaxSeconds,
  hotkeyPretty,
  isHostedModel,
  isLocalCustomEndpoint,
  keySlotFor,
  modelCode,
  modelName,
  providerFor,
} from "./providers";
import { Dock } from "./Dock";
import { Home } from "./Home";
import { MacPermissions } from "./MacPermissions";
import coins from "./coins.json";
import "./style.css";

// WebView2 freezes requestAnimationFrame while the main window is hidden (e.g. silent --startup boot).
if (typeof window !== "undefined" && typeof window.requestAnimationFrame === "function") {
  const nativeRaf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (cb: FrameRequestCallback): number => {
    if (typeof document !== "undefined" && document.hidden) {
      return window.setTimeout(() => cb(performance.now()), 16);
    }
    return nativeRaf(cb);
  };
}

const pages = [
  "Home",
  "Meetings",
  "Dictionary",
  "Settings",
  "About",
] as const;
type Page = (typeof pages)[number];
const icons = [HomeIcon, Headphones, BookOpen, Settings2, Coffee];

const THEME_CARDS = [
  { id: "Midnight", blurb: "Obsidian dark with sleek left sidebar." },
  { id: "Glass", blurb: "Translucent pastel with floating bottom dock." },
  { id: "Comic", blurb: "Sunny ink sheet with colorful folder tabs." },
  { id: "Paper", blurb: "Editorial newspaper masthead and serif type." },
] as const;

function useSaved<T>(name: string, fallback: T): [T, (next: T) => void] {
  const [value, set] = useState<T>(() => {
    try {
      const raw = localStorage.getItem(name);
      return raw ? (JSON.parse(raw) as T) : fallback;
    } catch {
      return fallback;
    }
  });
  return [
    value,
    (next) => {
      localStorage.setItem(name, JSON.stringify(next));
      set(next);
    },
  ];
}

function MeetingPlayer({
  id,
  hasVideo,
  fallbackDuration,
}: {
  id: string;
  hasVideo?: boolean;
  fallbackDuration: number;
}) {
  const mediaRef = useRef<HTMLMediaElement | null>(null);
  const [audioSrc, setAudioSrc] = useState("");
  const [videoSrc, setVideoSrc] = useState("");
  const [peaks, setPeaks] = useState<number[]>([]);
  const [playing, setPlaying] = useState(false);
  const [time, setTime] = useState(0);
  const [duration, setDuration] = useState(fallbackDuration);
  const [rate, setRate] = useState(1);
  const [error, setError] = useState(false);

  const [videoError, setVideoError] = useState(false);

  useEffect(() => {
    let live = true;
    let aUrl = "";
    let vUrl = "";
    setPlaying(false);
    setTime(0);
    setDuration(fallbackDuration);
    setError(false);
    setVideoError(false);

    invoke<ArrayBuffer>("playback", { id })
      .then((bytes) => {
        if (!live || !bytes) return;
        aUrl = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
        setAudioSrc(aUrl);
      })
      .catch(() => {
        if (live && !hasVideo) setError(true);
      });

    invoke<number[]>("waveform", { id })
      .then((bars) => {
        if (live && Array.isArray(bars) && bars.length) setPeaks(bars);
      })
      .catch(() => {});

    if (hasVideo) {
      invoke<ArrayBuffer>("playback_video", { id })
        .then((bytes) => {
          if (!live || !bytes) return;
          vUrl = URL.createObjectURL(new Blob([bytes], { type: "video/mp4" }));
          setVideoSrc(vUrl);
        })
        .catch(() => {
          if (live) setVideoError(true);
        });
    } else {
      setVideoSrc("");
    }

    return () => {
      live = false;
      if (aUrl) URL.revokeObjectURL(aUrl);
      if (vUrl) URL.revokeObjectURL(vUrl);
    };
  }, [id, hasVideo, fallbackDuration]);

  const togglePlay = () => {
    const el = mediaRef.current;
    if (!el) return;
    if (el.paused) {
      el.play().catch(() => {});
    } else {
      el.pause();
    }
  };

  const seekTo = (next: number) => {
    const el = mediaRef.current;
    const clamped = Math.max(0, Math.min(duration || fallbackDuration || 1, next));
    setTime(clamped);
    if (el) el.currentTime = clamped;
  };

  const cycleRate = () => {
    const rates = [1, 1.25, 1.5, 2];
    const next = rates[(rates.indexOf(rate) + 1) % rates.length];
    setRate(next);
    if (mediaRef.current) mediaRef.current.playbackRate = next;
  };

  if (error) {
    return <p>Recording media is unavailable on disk.</p>;
  }

  const progress = duration > 0 ? time / duration : 0;
  const bars = peaks.length ? peaks : Array.from({ length: 64 }, (_, i) => 0.16 + ((i * 19) % 70) / 100);

  return (
    <div className="meeting-stage">
      {hasVideo && !videoError ? (
        <div className="video-frame">
          <video
            ref={(el) => {
              mediaRef.current = el;
            }}
            src={videoSrc || undefined}
            playsInline
            onClick={togglePlay}
            onPlay={() => setPlaying(true)}
            onPause={() => setPlaying(false)}
            onEnded={() => setPlaying(false)}
            onTimeUpdate={(e) => setTime(e.currentTarget.currentTime)}
            onLoadedMetadata={(e) => {
              if (Number.isFinite(e.currentTarget.duration)) {
                setDuration(e.currentTarget.duration);
              }
            }}
          />
        </div>
      ) : (
        <audio
          ref={(el) => {
            mediaRef.current = el;
          }}
          src={audioSrc || undefined}
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onEnded={() => setPlaying(false)}
          onTimeUpdate={(e) => setTime(e.currentTarget.currentTime)}
          onLoadedMetadata={(e) => {
            if (Number.isFinite(e.currentTarget.duration)) {
              setDuration(e.currentTarget.duration);
            }
          }}
        />
      )}

      <div
        className="waveform-box"
        role="slider"
        aria-label="Audio waveform seek"
        aria-valuemin={0}
        aria-valuemax={Math.round(duration || 1)}
        aria-valuenow={Math.round(time)}
        onClick={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
          seekTo(ratio * (duration || fallbackDuration));
        }}
      >
        {bars.map((v, idx) => (
          <span
            key={idx}
            className={idx / bars.length <= progress ? "played" : ""}
            style={{ height: Math.max(12, Math.round(v * 100)) + "%" }}
          />
        ))}
      </div>

      <div className="player-controls">
        <button
          className="primary small-btn"
          disabled={!audioSrc && !videoSrc}
          onClick={togglePlay}
        >
          {playing ? <Pause /> : <Play />}
          {playing ? "Pause" : "Play"}
        </button>
        <button
          className="small-btn"
          title="Back 10 seconds"
          disabled={!audioSrc && !videoSrc}
          onClick={() => seekTo(time - 10)}
        >
          <RotateCcw /> 10s
        </button>
        <button
          className="small-btn"
          title="Forward 10 seconds"
          disabled={!audioSrc && !videoSrc}
          onClick={() => seekTo(time + 10)}
        >
          <RotateCw /> 10s
        </button>
        <input
          className="player-seek"
          type="range"
          min={0}
          max={Math.max(1, duration || fallbackDuration)}
          step={0.25}
          value={Math.min(time, Math.max(1, duration || fallbackDuration))}
          aria-label="Playback position"
          onChange={(e) => seekTo(Number(e.target.value))}
        />
        <button className="small-btn" title="Playback speed" onClick={cycleRate}>
          {rate}x
        </button>
        <span className="player-time">
          {clock(time)} / {clock(duration || fallbackDuration)}
        </span>
      </div>
    </div>
  );
}

function App() {
  const [hw, setHardware] = useState<Hardware>();
  const [model, choose] = useSaved("model", "");
  const [theme, setTheme] = useSaved("theme", "Midnight");
  const [language, setLanguage] = useSaved("language", "auto");
  const [arabicMode, setArabicMode] = useSaved("arabicMode", "arabic_script");
  const [notes, setNotes] = useSaved<Note[]>("notes", []);
  const [words, setWords] = useSaved<string[]>("words", []);
  const [ignored, setIgnored] = useSaved<string[]>("ignored", []);
  const [suggestEnabled, setSuggestEnabled] = useSaved("suggestEnabled", true);
  const [dockPos, setDockPos] = useSaved<"bottom" | "right" | "off">("dockPos", "bottom");
  const [dockIdleOpacity, setDockIdleOpacity] = useSaved<number>("dockIdleOpacity", 100);
  const [dockHoverButtons, setDockHoverButtons] = useSaved<boolean>("dockHoverButtons", true);
  const [caretIndicator, setCaretIndicator] = useSaved<boolean>("caretIndicator", true);
  const [liveChunking, setLiveChunking] = useSaved<boolean>("liveChunking", true);
  const [liveTyping, setLiveTyping] = useSaved<boolean>("liveTyping", false);
  const [holdHotkey, setHoldHotkey] = useSaved("holdHotkey", "");
  const [toggleHotkey, setToggleHotkey] = useSaved("toggleHotkey", "");
  const [autoPaste, setAutoPaste] = useSaved("autoPaste", true);
  const [restoreClipboard, setRestoreClipboard] = useSaved("restoreClipboard", true);
  const [chimeEnabled, setChimeEnabled] = useSaved("chimeEnabled", true);
  const [muteBackground, setMuteBackground] = useSaved("muteBackground", true);
  const [inputDevice, setInputDevice] = useSaved("inputDevice", "");
  const [captureSystemAudio, setCaptureSystemAudio] = useSaved("captureSystemAudio", true);
  const [recordScreen, setRecordScreen] = useSaved("recordScreen", false);
  const [customApi, setCustomApi] = useSaved<CustomApiConfig>("customApi", DEFAULT_CUSTOM_API);
  const [cleanupCfg, setCleanupCfg] = useSaved<CleanupConfig>("cleanupCfg", DEFAULT_CLEANUP_CONFIG);
  const [backupFolder, setBackupFolder] = useSaved("backupFolder", "");

  // Session-only API keys (kept strictly in memory, never written to localStorage).
  const [apiKeys, setApiKeys] = useState<Record<string, string>>({});
  const [cleanupKey, setCleanupKey] = useState("");

  const [page, go] = useState<Page>(model ? "Home" : "Settings");
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [progress, setProgress] = useState(0);
  const [recording, setRecording] = useState(false);
  const [recordingMeeting, setRecordingMeeting] = useState(false);
  const [pending, setPending] = useState<StagedInfo | null>(null);
  const [elapsed, setElapsed] = useState(0);
  const [level, setLevel] = useState<number[]>(Array(42).fill(0));
  const [query, setQuery] = useState("");
  const [word, setWord] = useState("");
  const [flyingWord, setFlyingWord] = useState("");
  const [recentWord, setRecentWord] = useState("");
  const [coin, pickCoin] = useState(coins[0]);
  const [selectedMeeting, setSelectedMeeting] = useState("");
  const [meetingTab, setMeetingTab] = useState<"transcript" | "summary" | "raw">("transcript");
  const [removeId, setRemoveId] = useState("");
  const [dockDoneFlash, setDockDoneFlash] = useState(false);
  const [dockDoneLabel, setDockDoneLabel] = useState("");
  const [copyPromptText, setCopyPromptText] = useState("");
  // What the floating bar says when a dictation fails or is slow.
  const [problem, setProblem] = useState("");
  const [slow, setSlow] = useState(false);
  const [engineStatus, setEngineStatus] = useState<EngineStatus>();
  const [startupStatus, setStartupStatus] = useState<StartupStatus | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<number | null>(null);
  const [updateChecked, setUpdateChecked] = useState(false);
  const [updateSnooze, setUpdateSnooze] = useSaved<{ version: string; until: number } | null>(
    "updateSnooze",
    null,
  );
  const [targetState, setTargetState] = useState<"editable" | "not_editable" | "unknown" | "">("");
  const [targetApp, setTargetApp] = useState("");
  const [livePreview, setLivePreview] = useState("");
  const [permissions, setPermissions] = useState<Permissions | null>(null);
  const [captureTargets, setCaptureTargets] = useState<CaptureTarget[]>([]);
  const [captureTargetId, setCaptureTargetId] = useState("");
  const [captureFilter, setCaptureFilter] = useState<"all" | "screens" | "apps">("all");
  const [loadingTargets, setLoadingTargets] = useState(false);

  const autoRef = useRef(false);
  const meetingRef = useRef(false);
  const targetAppRef = useRef("");
  const targetHwndRef = useRef(0);
  const targetCaretRef = useRef<TargetContext["caretRect"]>(null);
  const copyPromptRef = useRef("");
  copyPromptRef.current = copyPromptText;
  const lockRef = useRef(false);
  const recordingRef = useRef(false);
  const startPromiseRef = useRef<Promise<boolean> | null>(null);
  const holdModeRef = useRef<"none" | "hold" | "tap_pending" | "toggle">("none");
  const holdStartRef = useRef(0);
  const tapTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const initDefaultsRef = useRef(false);
  // Seconds of work per second of speech, for each model used since the app opened.
  const speedRef = useRef<Record<string, number>>({});

  // Refs to keep event listeners always seeing latest handlers without re-subscribing.
  const toggleRef = useRef<(global?: boolean, asMeeting?: boolean) => void>(() => {});
  const holdEventRef = useRef<(pressed: boolean) => void>(() => {});
  const cancelHoldRef = useRef<() => void>(() => {});
  const captureEndedRef = useRef<() => void>(() => {});
  const dockSyncRef = useRef<() => void>(() => {});
  const dockActionRef = useRef<(action: string) => void>(() => {});
  const checkUpdatesRef = useRef<(manual: boolean) => void>(() => {});

  const meetingPage = page === "Meetings";
  const cloud = isHostedModel(model);
  const currentKeySlot = keySlotFor(model);
  const activeApiKey = currentKeySlot ? apiKeys[currentKeySlot] || "" : "";

  const ready = useMemo(() => {
    if (!model) return false;
    if (model === "vulkan") return !!hw?.engines?.vulkan;
    if (model === "vulkan-large") return !!hw?.engines?.vulkanLarge;
    if (model === "custom") {
      if (!customApi.endpoint.trim()) return false;
      return isLocalCustomEndpoint(customApi) || !!activeApiKey.trim();
    }
    if (cloud) return !!activeApiKey.trim();
    return !!hw?.ready.includes(model);
  }, [model, hw, customApi, activeApiKey, cloud]);

  const active = recording || !!busy;
  const mac = hw?.platform === "macos";
  const linux = hw?.platform === "linux";
  const canFilm = !!(hw?.engines?.screenVideo ?? hw?.engines?.ffmpeg);
  const activeModelLabel = modelName(model, customApi);
  const activeProvider = providerFor(model, customApi);
  const maxHostedSecs = hostedMaxSeconds(model, customApi);

  const allSuggestions = useMemo(
    () =>
      page === "Dictionary" && suggestEnabled
        ? suggestions(notes, words, ignored)
        : [],
    [page, suggestEnabled, notes, words, ignored],
  );
  const suggestion = allSuggestions[0];

  const load = () =>
    invoke<Hardware>("hardware").then((next) => {
      setHardware(next);
      if (next?.startup !== undefined) {
        setStartupStatus(next.startup ?? null);
      }
      if (!initDefaultsRef.current && next) {
        initDefaultsRef.current = true;
        // Auto-enable launch at startup on first run of an installed copy (unless user already configured it or OS blocked it).
        if (
          next.startup?.supported &&
          next.startup.installed &&
          !next.startup.enabled &&
          !next.startup.blockedByOs &&
          localStorage.getItem("startupInitialized") === null
        ) {
          localStorage.setItem("startupInitialized", "1");
          invoke<StartupStatus>("set_startup_enabled", { enabled: true })
            .then((st) => {
              if (st) setStartupStatus(st);
            })
            .catch(() => {});
        }
        // Initialize sensible platform hotkey & Qwen cleanup defaults once if never configured.
        if (localStorage.getItem("holdHotkey") === null) {
          setHoldHotkey(next.platform === "macos" ? "ctrl+cmd" : "ctrl+win");
        }
        if (localStorage.getItem("toggleHotkey") === null) {
          setToggleHotkey(next.platform === "macos" ? "cmd+shift+j" : "ctrl+shift+j");
        }
        if (localStorage.getItem("cleanupCfg") === null && next.engines?.qwen) {
          setCleanupCfg({ ...DEFAULT_CLEANUP_CONFIG, provider: "qwen" });
        }
        // A model that's already here needs no visit to Settings first.
        if (!localStorage.getItem("model") && next.ready.length) {
          choose(next.ready[next.ready.length - 1]);
        }
        // One-time auto-upgrade from CPU models (e.g. preview-0.3.0-1) to fast Vulkan GPU when detected.
        const savedModel = (() => {
          try {
            return JSON.parse(localStorage.getItem("model") || '""') as string;
          } catch {
            return "";
          }
        })();
        const isCpuOnly =
          !savedModel ||
          savedModel === "tiny" ||
          savedModel === "base" ||
          savedModel === "small" ||
          savedModel === "large-v3-turbo";
        if (
          next.engines?.vulkan &&
          localStorage.getItem("vulkanUpgraded") === null &&
          isCpuOnly
        ) {
          localStorage.setItem("vulkanUpgraded", "1");
          choose("vulkan");
          if (next.engines?.qwen && cleanupCfg.provider === "off") {
            setCleanupCfg({ ...DEFAULT_CLEANUP_CONFIG, provider: "qwen" });
          }
        }
      }
      return next;
    });

  function navigate(p: Page) {
    go(p);
    setQuery("");
    setRemoveId("");
    setError("");
  }

  function notify(msg: string) {
    setMessage(msg);
  }

  async function run(label: string, fn: () => Promise<void>, speaking = false) {
    if (lockRef.current) return;
    lockRef.current = true;
    setError("");
    setProblem("");
    setBusy(label);
    try {
      await fn();
    } catch (e) {
      const reason = (e instanceof Error ? e.message : String(e)).trim();
      if (speaking) {
        const silent = /no speech|didn't hear|no audio/i.test(reason);
        setError(
          silent || reason.startsWith("Allow the")
            ? reason
            : `Something went wrong. ${reason}`,
        );
        setProblem(
          silent
            ? "Didn't hear anything"
            : reason.startsWith("Allow the microphone")
              ? "Allow the microphone"
              : "Something went wrong",
        );
        setDockDoneFlash(false);
        if (chimeEnabled) playChime("error");
      } else {
        setError(reason);
      }
    } finally {
      lockRef.current = false;
      setSlow(false);
      setBusy("");
    }
  }

  function copy(text: string) {
    const clean = text.replace(/\u200e/g, "");
    invoke("copy_text", { text: clean })
      .then(() => notify("Copied"))
      .catch((e) => setError(String(e)));
  }

  const dockStatus = recording
    ? "recording"
    : busy
      ? slow
        ? "slow"
        : "busy"
      : problem
        ? "error"
      : pending
        ? "review"
        : copyPromptText
          ? "copy_prompt"
          : dockDoneFlash
            ? "done"
            : engineStatus?.whisperState === "starting"
              ? "loading"
              : !ready
                ? "setup"
                : "idle";

  const effectiveDockPos =
    dockPos === "off" && (copyPromptText || dockDoneFlash) ? "bottom" : dockPos;

  const dockMessage =
    dockStatus === "error"
      ? problem
      : dockStatus === "slow"
        ? "Still working…"
      : dockStatus === "loading"
      ? "Starting GPU…"
      : dockStatus === "review"
        ? "Review clip"
        : dockStatus === "copy_prompt"
          ? "Not pasted — copy?"
          : dockStatus === "done"
            ? dockDoneLabel || "Done"
            : dockStatus === "setup"
              ? "Set up model"
              : "";

  const hotkeyHint = holdHotkey
    ? hotkeyPretty(holdHotkey, hw?.platform)
    : toggleHotkey
      ? hotkeyPretty(toggleHotkey, hw?.platform)
      : "";

  dockSyncRef.current = () => {
    invoke("dock_state", {
      state: {
        status: dockStatus,
        theme,
        position: effectiveDockPos,
        meetingActive: recordingMeeting,
        hotkeyLabel: hotkeyHint,
        message: dockMessage,
        idleOpacity: dockIdleOpacity,
        hoverButtons: dockHoverButtons,
        targetState,
        targetApp,
        livePreview,
      },
    }).catch(() => {});
  };

  function checkForUpdates(manual: boolean) {
    if (checkingUpdate || updateProgress !== null) return;
    setCheckingUpdate(true);
    invoke<UpdateInfo | null>("check_for_update")
      .then((info) => {
        setUpdateChecked(true);
        if (info && info.version) {
          setUpdateInfo(info);
          if (manual) {
            setUpdateSnooze(null);
            notify(`WhisperLM v${info.version} is available`);
          }
        } else {
          setUpdateInfo(null);
          if (manual) notify("WhisperLM is up to date");
        }
      })
      .catch((e) => {
        if (manual) setError(String(e));
      })
      .finally(() => setCheckingUpdate(false));
  }

  checkUpdatesRef.current = checkForUpdates;

  function applyUpdate(info: UpdateInfo) {
    if (updateProgress !== null || recording || !!busy) return;
    setError("");
    setUpdateProgress(0);
    invoke<string>("install_update", { info })
      .then((status) => {
        if (status === "relaunching") {
          notify(`Installing WhisperLM v${info.version}…`);
        } else {
          setUpdateProgress(null);
          notify(status || `Downloaded WhisperLM v${info.version}`);
        }
      })
      .catch((e) => {
        setUpdateProgress(null);
        setError(String(e));
      });
  }

  const showUpdateBanner =
    !!updateInfo &&
    (!updateSnooze ||
      updateSnooze.version !== updateInfo.version ||
      Date.now() >= updateSnooze.until);

  useEffect(() => {
    load().catch((e) => setError(String(e)));
    if (chimeEnabled) warmChime();
    const subs = [
      listen<number>("progress", (e) => setProgress(e.payload)),
      listen<number>("update-progress", (e) =>
        setUpdateProgress(Math.max(0, Math.min(100, Number(e.payload) || 0))),
      ),
      listen("check-updates", () => {
        go("Settings");
        checkUpdatesRef.current(true);
      }),
      listen<number>("level", (e) =>
        setLevel((a) => [...a.slice(1), Math.max(0, Math.min(1, e.payload))]),
      ),
      listen("dictate", () => toggleRef.current(true, false)),
      listen<boolean>("hold", (e) => holdEventRef.current(!!e.payload)),
      listen("hold-cancel", () => cancelHoldRef.current()),
      listen("capture-ended", () => captureEndedRef.current()),
      listen<string>("dock-action", (e) => dockActionRef.current(e.payload)),
      listen<EngineStatus>("engine-status", (e) => {
        if (e.payload) setEngineStatus(e.payload);
      }),
      listen<StartupStatus>("startup-changed", (e) => {
        if (e.payload) setStartupStatus(e.payload);
      }),
      listen<{ text?: string }>("live-transcript", (e) => {
        const txt = (e.payload?.text || "").trim();
        if (txt) setLivePreview(txt);
      }),
    ];
    invoke<EngineStatus>("engine_status")
      .then((s) => {
        if (s) setEngineStatus(s);
      })
      .catch(() => {});
    // Check automatically on every launch and every 6 hours while running in the background.
    const bootUpdateTimer = setTimeout(() => checkUpdatesRef.current(false), 2500);
    const periodicUpdateTimer = setInterval(
      () => checkUpdatesRef.current(false),
      6 * 3600 * 1000,
    );
    return () => {
      clearTimeout(bootUpdateTimer);
      clearInterval(periodicUpdateTimer);
      subs.forEach((s) => s.then((off) => off()));
    };
  }, []);

  useEffect(() => {
    invoke("configure_dock", { position: effectiveDockPos }).catch((e) =>
      setError(String(e)),
    );
    dockSyncRef.current();
  }, [effectiveDockPos]);

  useEffect(() => {
    dockSyncRef.current();
  }, [
    dockStatus,
    dockMessage,
    theme,
    recordingMeeting,
    hotkeyHint,
    dockIdleOpacity,
    dockHoverButtons,
    targetState,
    targetApp,
    livePreview,
  ]);

  // While dictating into another app, track focus & caret changes live so clicking into a text
  // box mid-speech immediately flips the bar and caret beacon to pulsing blue.
  useEffect(() => {
    if (!recording || recordingMeeting || !autoRef.current) return;
    let activePoll = true;
    let inflight = false;
    const poll = () => {
      if (!activePoll || inflight) return;
      inflight = true;
      invoke<TargetContext | undefined>("inspect_target")
        .then((ctx) => {
          if (!activePoll || !ctx) return;
          setTargetState(ctx.fieldState);
          if (ctx.appName) {
            targetAppRef.current = ctx.appName;
            setTargetApp(ctx.appName);
          }
          if (ctx.hwnd) targetHwndRef.current = ctx.hwnd;
          targetCaretRef.current = ctx.caretRect || null;
          if (caretIndicator && ctx.fieldState === "editable" && ctx.caretRect) {
            invoke("caret_indicator", {
              visible: true,
              x: ctx.caretRect.x,
              y: ctx.caretRect.y,
              height: ctx.caretRect.height,
              mode: "recording",
            }).catch(() => {});
          } else {
            invoke("caret_indicator", { visible: false }).catch(() => {});
          }
        })
        .catch(() => {})
        .finally(() => {
          inflight = false;
        });
    };
    const timer = setInterval(poll, 420);
    return () => {
      activePoll = false;
      clearInterval(timer);
    };
  }, [recording, recordingMeeting, caretIndicator]);

  // Hide or transition the pulsing caret beacon whenever dictation moves to processing or idle.
  useEffect(() => {
    if (recording && !recordingMeeting) return;
    if (busy && autoRef.current && caretIndicator && targetCaretRef.current) {
      const r = targetCaretRef.current;
      invoke("caret_indicator", {
        visible: true,
        x: r.x,
        y: r.y,
        height: r.height,
        mode: "busy",
      }).catch(() => {});
    } else {
      invoke("caret_indicator", { visible: false }).catch(() => {});
    }
  }, [recording, recordingMeeting, busy, caretIndicator]);

  useEffect(() => {
    if (!hw) return;
    invoke("configure_hotkeys", { holdHotkey, toggleHotkey }).catch(() => {});
  }, [hw?.platform, holdHotkey, toggleHotkey]);

  useEffect(() => {
    if (!hw || !model) return;
    invoke("warmup_engines", {
      model,
      cleanupProvider: cleanupCfg.provider,
    }).catch(() => {});
  }, [hw?.engines?.vulkanServer, model, cleanupCfg.provider]);

  const refreshCaptureTargets = () => {
    setLoadingTargets(true);
    invoke<CaptureTarget[]>("list_capture_targets", { withPreviews: true })
      .then((list) => {
        if (!Array.isArray(list)) return;
        setCaptureTargets(list);
        setCaptureTargetId((cur) =>
          cur && list.some((t) => t.id === cur) ? cur : list[0]?.id || "",
        );
      })
      .catch(() => {})
      .finally(() => setLoadingTargets(false));
  };

  useEffect(() => {
    if (page === "Meetings" && recordScreen && canFilm) {
      refreshCaptureTargets();
    }
  }, [page, recordScreen, canFilm, permissions?.screen]);

  // People allow these in System Settings, so look again while a page that shows them is open.
  const watchPermissions =
    mac && (page === "Home" || page === "Settings" || page === "Meetings");
  useEffect(() => {
    if (!watchPermissions) return;
    const look = () =>
      invoke<Permissions | null>("permissions")
        .then((p) =>
          setPermissions((old) =>
            JSON.stringify(old) === JSON.stringify(p) ? old : p || null,
          ),
        )
        .catch(() => {});
    look();
    const timer = setInterval(look, 1500);
    return () => clearInterval(timer);
  }, [watchPermissions]);

  // The list of microphones is only there once macOS lets WhisperLM hear.
  useEffect(() => {
    if (permissions?.microphone === "granted") load().catch(() => {});
  }, [permissions?.microphone]);

  useEffect(() => {
    if (!message) return;
    const timer = setTimeout(() => setMessage(""), 2600);
    return () => clearTimeout(timer);
  }, [message]);

  useEffect(() => {
    if (!problem) return;
    const timer = setTimeout(() => setProblem(""), 6000);
    return () => clearTimeout(timer);
  }, [problem]);

  useEffect(() => {
    if (!dockDoneFlash) return;
    const timer = setTimeout(() => {
      setDockDoneFlash(false);
      setDockDoneLabel("");
    }, 1200);
    return () => clearTimeout(timer);
  }, [dockDoneFlash]);

  useEffect(() => {
    if (!copyPromptText) return;
    const timer = setTimeout(() => setCopyPromptText(""), 15000);
    return () => clearTimeout(timer);
  }, [copyPromptText]);

  useEffect(() => {
    if (!recording) return;
    const started = Date.now();
    const interval = setInterval(
      () => setElapsed((Date.now() - started) / 1000),
      250,
    );
    return () => clearInterval(interval);
  }, [recording]);

  function resolveCleanupPayload() {
    if (cleanupCfg.provider === "off") return null;
    if (cleanupCfg.provider === "qwen") {
      return hw?.engines?.qwen ? { provider: "qwen" } : null;
    }
    const keyForCleanup =
      cleanupKey.trim() ||
      (cleanupCfg.provider === "gemini"
        ? apiKeys.gemini
        : cleanupCfg.provider === "openai"
          ? apiKeys.openai
          : cleanupCfg.provider === "groq"
            ? apiKeys.groq
            : apiKeys.custom) ||
      "";
    if (!keyForCleanup.trim() && cleanupCfg.provider !== "custom") return null;
    return {
      provider: cleanupCfg.provider,
      apiKey: keyForCleanup || null,
      endpoint: cleanupCfg.endpoint.trim() || null,
      model: cleanupCfg.model.trim() || null,
      format: cleanupCfg.format,
    };
  }

  /** Waits for a dictation, but never in silence: a word after 7 seconds, and the truth when it's stuck. */
  async function dictationResult(job: Promise<string>, seconds: number) {
    const speed = speedRef.current[model];
    // The first use of a model also has to load it. After that its own speed says what's too long.
    const limit = cloud
      ? 9 + seconds / 4
      : speed === undefined
        ? 30 + seconds * 3
        : Math.max(9, 3 * speed * seconds + 3);
    const started = performance.now();
    const note = setTimeout(() => setSlow(true), 7000);
    try {
      const text = await within(
        job,
        limit,
        "The speech model didn't answer. Your recording is still here, so you can try again.",
      );
      speedRef.current[model] =
        (performance.now() - started) / 1000 / Math.max(1, seconds);
      return text;
    } finally {
      clearTimeout(note);
      setSlow(false);
    }
  }

  async function convert(staged: StagedInfo, allowUpload = false) {
    setPending(staged);
    if (cloud && !allowUpload) {
      if (autoRef.current) {
        invoke("dock_action", { action: "open" }).catch(() => {});
        navigate(meetingRef.current ? "Meetings" : "Home");
      }
      return;
    }
    setBusy(
      cloud
        ? `Transcribing with ${activeProvider}`
        : `Transcribing with ${activeModelLabel}`,
    );
    const t0 = performance.now();
    const job = invoke<string>("transcribe", {
      model,
      language,
      arabicMode,
      words: cloud && model !== "gemini" ? [] : words,
      apiKey: cloud ? activeApiKey : null,
      groqKey: model === "groq" || model === "groq-large" ? activeApiKey : null,
      customApi:
        model === "custom"
          ? {
              format: customApi.format,
              endpoint: customApi.endpoint,
              model: customApi.model,
              apiKey: activeApiKey || null,
              headerName: customApi.headerName || null,
            }
          : null,
      allowUpload,
    });
    const rawText = meetingRef.current
      ? await job
      : await dictationResult(job, staged.seconds);
    const elapsedSec = ((performance.now() - t0) / 1000).toFixed(2);

    const alreadyTyped = (staged.alreadyTyped || "").trim();
    let finalText = rawText;
    let tailToPaste = rawText;
    let rawSaved: string | undefined;
    const cleanupApi = resolveCleanupPayload();

    if (alreadyTyped) {
      // Earlier phrases were already pasted live; polish & paste only the remaining untyped tail.
      let tail = rawText.trim();
      if (tail.toLowerCase().startsWith(alreadyTyped.toLowerCase())) {
        tail = tail.slice(alreadyTyped.length).trim();
      } else {
        tail = "";
      }
      if (cleanupApi && tail.split(/\s+/).filter(Boolean).length >= 3) {
        setBusy(
          cleanupApi.provider === "qwen"
            ? "Polishing with Qwen 3 4B"
            : "Polishing transcript",
        );
        try {
          const cleanedTail = await within(
            invoke<string>("edit_text", {
              text: tail,
              summary: false,
              language,
              arabicMode,
              words,
              cleanupApi,
            }),
            10 + tail.split(/\s+/).length / 4,
            "Clean-up took too long.",
          );
          if (cleanedTail && cleanedTail.trim()) {
            tail = cleanedTail.trim();
          }
        } catch {
          // Keep raw tail if cleanup is unavailable.
        }
      }
      tailToPaste = tail;
      finalText = tail ? `${alreadyTyped} ${tail}` : alreadyTyped;
    } else if (cleanupApi && rawText.trim().split(/\s+/).length >= 3) {
      setBusy(
        cleanupApi.provider === "qwen"
          ? "Polishing with Qwen 3 4B"
          : "Polishing transcript",
      );
      try {
        const cleaned = await within(
          invoke<string>("edit_text", {
            text: rawText,
            summary: false,
            language,
            arabicMode,
            words,
            cleanupApi,
          }),
          10 + rawText.split(/\s+/).length / 4,
          "Clean-up took too long.",
        );
        if (cleaned && cleaned.trim() && cleaned.trim() !== rawText.trim()) {
          finalText = cleaned.trim();
          tailToPaste = finalText;
          rawSaved = rawText.trim();
        }
      } catch {
        // Keep raw transcription if cleanup engine is unavailable or busy.
      }
    }

    const id =
      crypto.randomUUID?.() ??
      Array.from(crypto.getRandomValues(new Uint8Array(18)), (b) =>
        b.toString(16).padStart(2, "0"),
      ).join("");

    let hasSavedVideo = false;
    if (meetingRef.current) {
      const saved = await invoke<boolean>("save_recording", { id });
      hasSavedVideo = !!saved;
    }

    const note: Note = {
      id,
      date: Date.now(),
      seconds: staged.seconds,
      meeting: meetingRef.current,
      text: finalText,
      raw: rawSaved,
      video: hasSavedVideo || undefined,
      app: !meetingRef.current ? targetAppRef.current || undefined : undefined,
      model,
      modelLabel: activeModelLabel,
    };

    try {
      setNotes([note, ...notes]);
    } catch {
      if (note.meeting) await invoke("remove_audio", { id: note.id });
      throw new Error(
        "History storage is full. Remove older transcripts, then retry this clip.",
      );
    }

    setPending(null);
    setElapsed(0);
    setLivePreview("");
    setTargetState("");
    setTargetApp("");
    setQuery("");
    if (note.meeting) {
      setSelectedMeeting(note.id);
      setMeetingTab("transcript");
    }
    await invoke("discard");
    invoke("caret_indicator", { visible: false }).catch(() => {});

    if (autoRef.current && !note.meeting && !cloud) {
      if (autoPaste && !document.hasFocus()) {
        if (alreadyTyped && !tailToPaste) {
          setDockDoneLabel("Done");
          setDockDoneFlash(true);
          notify(`Typed in ${elapsedSec}s`);
        } else {
          const res = await invoke<{ status?: string; message?: string } | undefined>(
            "paste_text",
            {
              text: tailToPaste,
              restoreClipboard,
              targetHwnd: targetHwndRef.current || null,
            },
          );
          if (res?.status === "not_pasted") {
            setDockDoneFlash(false);
            setCopyPromptText(tailToPaste || finalText);
            notify("Not pasted — click Copy on the bar");
          } else if (res?.status === "clipboard") {
            setDockDoneLabel("Copied");
            setDockDoneFlash(true);
            notify(
              res.message ||
                `Copied — press ${mac ? "Command" : "Ctrl"} + V to paste`,
            );
          } else {
            setDockDoneLabel("Done");
            setDockDoneFlash(true);
            notify(`Pasted in ${elapsedSec}s`);
          }
        }
      } else {
        copy(finalText);
        setDockDoneLabel("Copied");
        setDockDoneFlash(true);
      }
    } else if (!note.meeting) {
      setDockDoneLabel("Done");
      setDockDoneFlash(true);
      notify(`Transcribed in ${elapsedSec}s`);
    } else {
      setDockDoneLabel("Done");
      setDockDoneFlash(true);
    }
    targetHwndRef.current = 0;
    targetCaretRef.current = null;
    autoRef.current = false;
  }

  function finishCapture() {
    if (tapTimerRef.current) {
      clearTimeout(tapTimerRef.current);
      tapTimerRef.current = null;
    }
    holdModeRef.current = "none";
    recordingRef.current = false;
    const inflightStart = startPromiseRef.current;
    run("Finishing recording", async () => {
      if (inflightStart) {
        const startedOk = await inflightStart;
        if (!startedOk) {
          setRecording(false);
          setRecordingMeeting(false);
          return;
        }
      }
      setRecording(false);
      setRecordingMeeting(false);
      const raw = await invoke<StagedInfo | number>("finish");
      if (chimeEnabled) playChime("stop");
      const info: StagedInfo =
        typeof raw === "number" ? { seconds: raw, hasVideo: false } : raw;
      await convert(info);
    }, true);
  }

  function startCapture(global: boolean, asMeeting: boolean, mode: "hold" | "toggle") {
    if (pending) {
      if (global) {
        invoke("dock_action", { action: "open" }).catch(() => {});
        navigate(meetingRef.current ? "Meetings" : "Home");
      }
      return;
    }
    if (!ready) {
      if (global) invoke("dock_action", { action: "open" }).catch(() => {});
      navigate("Settings");
      notify("Select or download a transcription model first");
      return;
    }
    if (lockRef.current || startPromiseRef.current || recordingRef.current) return;
    setError("");
    setProblem("");
    autoRef.current = global && !asMeeting;
    meetingRef.current = asMeeting;
    holdModeRef.current = mode;
    holdStartRef.current = Date.now();
    targetAppRef.current = "";
    targetHwndRef.current = 0;
    targetCaretRef.current = null;
    setTargetApp("");
    setTargetState("");
    setLivePreview("");
    setCopyPromptText("");
    setLevel(Array(42).fill(0));
    setElapsed(0);
    if (!global && asMeeting) {
      navigate("Meetings");
    }

    // Immediate visual & audio responsiveness (<15 ms) — no sluggish "Opening microphone" spinner flash.
    if (chimeEnabled) playChime("start");
    recordingRef.current = true;
    setRecordingMeeting(asMeeting);
    setRecording(true);

    const job = (async (): Promise<boolean> => {
      try {
        let lockedHwnd = 0;
        if (global && !asMeeting) {
          const ctx = await invoke<TargetContext | undefined>("inspect_target").catch(
            () => undefined,
          );
          if (ctx) {
            targetAppRef.current = ctx.appName || "";
            setTargetApp(ctx.appName || "");
            setTargetState(ctx.fieldState || "");
            lockedHwnd = ctx.hwnd || 0;
            targetHwndRef.current = lockedHwnd;
            targetCaretRef.current = ctx.caretRect || null;
            if (caretIndicator && ctx.fieldState === "editable" && ctx.caretRect) {
              invoke("caret_indicator", {
                visible: true,
                x: ctx.caretRect.x,
                y: ctx.caretRect.y,
                height: ctx.caretRect.height,
                mode: "recording",
              }).catch(() => {});
            }
          } else {
            const fallbackApp =
              (await invoke<string>("foreground_app").catch(() => "")) || "";
            targetAppRef.current = fallbackApp;
            setTargetApp(fallbackApp);
          }
        }
        const chosenTarget =
          asMeeting && recordScreen
            ? captureTargets.find((t) => t.id === captureTargetId) ||
              captureTargets[0] ||
              null
            : null;
        const enableLive = !asMeeting && !cloud && liveChunking;
        await invoke("start", {
          deviceName: inputDevice || null,
          includeSystem: asMeeting && captureSystemAudio,
          recordScreen: asMeeting && recordScreen && canFilm,
          screenTarget: chosenTarget,
          muteBackground: !mac && !linux && muteBackground && !asMeeting,
          muteDelayMs: chimeEnabled ? 140 : 0,
          liveConfig: enableLive
            ? {
                model,
                language,
                arabicMode,
                words,
                liveTyping:
                  !mac && !linux && liveTyping && autoPaste && global && !document.hasFocus(),
                restoreClipboard,
                targetHwnd: lockedHwnd,
              }
            : null,
        });
        return true;
      } catch (e) {
        const reason = (e instanceof Error ? e.message : String(e)).trim();
        recordingRef.current = false;
        setRecording(false);
        setRecordingMeeting(false);
        setTargetState("");
        setTargetApp("");
        setLivePreview("");
        invoke("caret_indicator", { visible: false }).catch(() => {});
        const silent = /no speech|didn't hear|no audio/i.test(reason);
        setError(
          silent || reason.startsWith("Allow the")
            ? reason
            : `Something went wrong. ${reason}`,
        );
        setProblem(
          silent
            ? "Didn't hear anything"
            : reason.startsWith("Allow the microphone")
              ? "Allow the microphone"
              : "Something went wrong",
        );
        setDockDoneFlash(false);
        if (chimeEnabled) playChime("error");
        return false;
      }
    })();
    startPromiseRef.current = job;
    job.finally(() => {
      if (startPromiseRef.current === job) {
        startPromiseRef.current = null;
      }
    });
  }

  function toggle(global = false, asMeeting = false) {
    if (recording || recordingRef.current) {
      finishCapture();
    } else {
      startCapture(global, asMeeting || (!global && meetingPage), "toggle");
    }
  }

  toggleRef.current = toggle;

  function dropCapture() {
    holdModeRef.current = "none";
    recordingRef.current = false;
    invoke("caret_indicator", { visible: false }).catch(() => {});
    setTargetState("");
    setTargetApp("");
    setLivePreview("");
    const inflightStart = startPromiseRef.current;
    run("Cancelling short tap", async () => {
      if (inflightStart) {
        await inflightStart;
      }
      setRecording(false);
      setRecordingMeeting(false);
      await invoke("finish").catch(() => {});
      await invoke("discard").catch(() => {});
    });
  }

  // The held keys turned out to be part of another app's shortcut.
  cancelHoldRef.current = () => {
    if (recording && holdModeRef.current === "hold") dropCapture();
  };

  holdEventRef.current = (pressed) => {
    if (pressed) {
      if (!recording && !busy) {
        startCapture(true, false, "hold");
      } else if (recording && holdModeRef.current === "tap_pending") {
        if (tapTimerRef.current) {
          clearTimeout(tapTimerRef.current);
          tapTimerRef.current = null;
        }
        holdModeRef.current = "toggle";
        notify("Hands-free dictation locked — press again to stop");
      } else if (recording && holdModeRef.current === "toggle") {
        finishCapture();
      }
    } else if (recording && holdModeRef.current === "hold") {
      const heldMs = Date.now() - holdStartRef.current;
      if (heldMs < 220) {
        holdModeRef.current = "tap_pending";
        tapTimerRef.current = setTimeout(() => {
          if (holdModeRef.current === "tap_pending") dropCapture();
        }, 380);
      } else {
        finishCapture();
      }
    }
  };

  captureEndedRef.current = () => {
    if (recording) finishCapture();
  };

  dockActionRef.current = (action) => {
    if (action === "ready") {
      dockSyncRef.current();
    } else if (action === "dictate") {
      toggle(true, false);
    } else if (action === "meeting") {
      if (recording && recordingMeeting) {
        finishCapture();
      } else if (!recording) {
        toggle(true, true);
      }
    } else if (action === "move") {
      setDockPos(dockPos === "right" ? "bottom" : "right");
      notify(
        dockPos === "right"
          ? "Dock moved to bottom edge"
          : "Dock moved to right edge",
      );
    } else if (action === "hide") {
      setDockPos("off");
      notify("Floating dock hidden (re-enable in Settings)");
    } else if (action === "copy_last") {
      const text = copyPromptRef.current.replace(/\u200e/g, "");
      setCopyPromptText("");
      if (text) {
        invoke("copy_text", { text })
          .then(() => {
            setDockDoneLabel("Copied");
            setDockDoneFlash(true);
            notify("Copied");
          })
          .catch((e) => setError(String(e)));
      }
    } else if (action === "dismiss_copy") {
      setCopyPromptText("");
    }
  };

  function addWord(value: string, animated = false) {
    const clean = value.trim();
    if (!clean) return;
    if (!words.some((w) => w.toLowerCase() === clean.toLowerCase())) {
      setWords([clean, ...words]);
      setRecentWord(clean);
      setTimeout(() => setRecentWord((cur) => (cur === clean ? "" : cur)), 900);
      if (animated) {
        setFlyingWord(clean);
        setTimeout(() => setFlyingWord((cur) => (cur === clean ? "" : cur)), 560);
      }
    } else {
      notify("Already in your dictionary");
    }
    setWord("");
  }

  async function summarizeMeeting(note: Note) {
    const cleanupApi = resolveCleanupPayload();
    if (!cleanupApi) {
      setError(
        "Enable AI Cleanup & Summaries (Local Qwen 3 4B or a Cloud API key) in Settings first.",
      );
      return;
    }
    await run("Writing meeting summary", async () => {
      const summary = await invoke<string>("edit_text", {
        text: note.text,
        summary: true,
        language,
        arabicMode,
        words,
        cleanupApi,
      });
      setNotes(notes.map((n) => (n.id === note.id ? { ...n, summary } : n)));
      setMeetingTab("summary");
      notify("Meeting summary ready");
    });
  }

  async function syncBackupNow(folderOverride?: string) {
    const target = folderOverride ?? backupFolder;
    if (!target) {
      setError("Choose a backup folder or detected cloud drive first.");
      return;
    }
    await run("Syncing backup", async () => {
      const merged = await invoke<{
        notes: Note[];
        words: string[];
        ignored: string[];
      }>("sync_backup", {
        folder: target,
        local: {
          version: 2,
          updatedAt: Date.now(),
          notes,
          words,
          ignored,
        },
      });
      setNotes(merged.notes);
      setWords(merged.words);
      setIgnored(merged.ignored);
      notify(`Synced ${merged.notes.length} transcripts & ${merged.words.length} words`);
    });
  }

  async function importLegacy() {
    await run("Importing WhisperLM data", async () => {
      const imported = await invoke<{
        notes: Note[];
        words: string[];
        ignored: string[];
      }>("import_legacy_data");
      const existingIds = new Set(notes.map((n) => n.id));
      const nextNotes = [
        ...notes,
        ...imported.notes.filter((n) => !existingIds.has(n.id)),
      ].sort((a, b) => b.date - a.date);
      const seenW = new Set(words.map((w) => w.toLowerCase()));
      const nextWords = [
        ...words,
        ...imported.words.filter((w) => !seenW.has(w.toLowerCase())),
      ];
      setNotes(nextNotes);
      setWords(nextWords);
      notify(
        `Imported ${imported.words.length} dictionary terms & ${imported.notes.length} dictations`,
      );
    });
  }

  const meetingsList = useMemo(
    () =>
      notes.filter(
        (n) =>
          n.meeting &&
          (n.text.toLowerCase().includes(query.toLowerCase()) ||
            (n.summary || "").toLowerCase().includes(query.toLowerCase())),
      ),
    [notes, query],
  );

  const activeMeeting = useMemo(() => {
    if (!meetingsList.length) return undefined;
    return (
      meetingsList.find((m) => m.id === selectedMeeting) || meetingsList[0]
    );
  }, [meetingsList, selectedMeeting]);

  const selectedCapture = useMemo(
    () =>
      captureTargets.find((t) => t.id === captureTargetId) || captureTargets[0],
    [captureTargets, captureTargetId],
  );

  const visibleCaptureTargets = useMemo(() => {
    if (captureFilter === "screens") {
      return captureTargets.filter(
        (t) => t.kind === "all_screens" || t.kind === "screen",
      );
    }
    if (captureFilter === "apps") {
      return captureTargets.filter((t) => t.kind === "window");
    }
    return captureTargets;
  }, [captureTargets, captureFilter]);

  const allowed =
    permissions?.microphone === "granted" && permissions.accessibility;
  const recommended = hw && recommend(hw);
  const holdPresets = mac
    ? HOLD_HOTKEYS_MAC
    : linux
      ? HOLD_HOTKEYS_LINUX
      : HOLD_HOTKEYS_WIN;
  const togglePresets = hw?.platform === "macos" ? TOGGLE_HOTKEYS_MAC : TOGGLE_HOTKEYS_WIN;
  const paperDate = useMemo(
    () =>
      new Date().toLocaleDateString(undefined, {
        weekday: "long",
        day: "numeric",
        month: "long",
        year: "numeric",
      }),
    [],
  );

  return (
    <div className={"app " + theme}>
      <aside>
        <div className="aside-top">
          <span className="paper-date">{paperDate}</span>
          <div className="brand">
            <i>
              <AudioLines />
            </i>
            WhisperLM
          </div>
          <div className="foot">
            <span className={"dot " + (recording ? "live" : "")} />
            {recording
              ? recordingMeeting
                ? "Recording meeting"
                : "Listening"
              : !cloud && hw?.engines?.metal
                ? hw.engines.gpuName || "Apple GPU"
                : !cloud && hw?.engines?.vulkanServer
                ? engineStatus?.whisperState === "starting"
                  ? "Warming GPU…"
                  : hw.engines.gpuName || "Vulkan GPU"
                : activeProvider}
            <small>
              {!cloud && hw?.engines?.vulkanServer
                ? activeModelLabel.replace(" · Vulkan GPU", "")
                : `Rust · ${activeModelLabel}`}
            </small>
          </div>
        </div>
        <nav>
          {pages.map((name, i) => {
            const Icon = icons[i];
            return (
              <button
                key={name}
                disabled={
                  active ||
                  (!!pending &&
                    name !== "Settings" &&
                    name !== (meetingRef.current ? "Meetings" : "Home"))
                }
                aria-current={page === name}
                onClick={() => navigate(name)}
              >
                <Icon />
                {name}
                {name === "Meetings" && recordingMeeting && (
                  <span className="rec-dot" />
                )}
              </button>
            );
          })}
        </nav>
      </aside>

      <main key={page}>
        <div className="content">
          {page !== "Home" ? (
            <div className="row heading">
              <h1>{page}</h1>
              <div className="actions">
                {page !== "Settings" && (
                  <button
                    className="pill"
                    disabled={active}
                    onClick={() => navigate("Settings")}
                    title="Change transcription model"
                  >
                    {cloud ? <Cloud /> : <ShieldCheck />}
                    <span>{activeModelLabel}</span>
                  </button>
                )}
              </div>
            </div>
          ) : (
            <div className="row home-top-bar">
              <button
                className="pill"
                disabled={active}
                onClick={() => navigate("Settings")}
                title="Change transcription model"
              >
                {cloud ? <Cloud /> : <ShieldCheck />}
                <span>{activeModelLabel}</span>
              </button>
            </div>
          )}

          {showUpdateBanner && updateInfo && (
            <section className="card-row update-banner" role="status">
              <div>
                <div className="model-head">
                  <Download />
                  <strong>WhisperLM v{updateInfo.version} is available</strong>
                  {updateInfo.sizeBytes > 0 && (
                    <code className="badge">{mb(updateInfo.sizeBytes)}</code>
                  )}
                </div>
                <p>
                  {updateInfo.canAutoInstall
                    ? "Downloads, upgrades cleanly in place, keeps your models and history, and relaunches automatically."
                    : "Downloads the latest package from GitHub Releases so you can upgrade while keeping all your data."}
                </p>
              </div>
              <div className="actions">
                <button
                  className="primary small-btn"
                  disabled={active || updateProgress !== null}
                  onClick={() => applyUpdate(updateInfo)}
                >
                  <Download />
                  {updateProgress !== null
                    ? `Updating ${updateProgress}%`
                    : "Update now"}
                </button>
                <button
                  className="small-btn"
                  disabled={updateProgress !== null}
                  onClick={() =>
                    setUpdateSnooze({
                      version: updateInfo.version,
                      until: Date.now() + 24 * 3600 * 1000,
                    })
                  }
                >
                  Later
                </button>
              </div>
            </section>
          )}

          {error && (
            <div className="error" role="alert">
              <span>{error}</span>
              <button onClick={() => setError("")} aria-label="Dismiss">
                <X />
              </button>
            </div>
          )}

          {/* ==============================================================
              HOME PAGE (Word counts, 30-day activity, 4 theme layouts & history)
             ============================================================== */}
          {page === "Home" && mac && permissions && !allowed && (
            <MacPermissions state={permissions} />
          )}
          {page === "Home" && (
            <Home
              theme={theme}
              notes={notes}
              hotkeyKeys={
                hotkeyHint
                  ? hotkeyHint.split(" + ").filter(Boolean)
                  : hw?.platform === "macos"
                    ? ["Control", "Command"]
                    : ["Ctrl", linux ? "Super" : "Win"]
              }
              recording={recording}
              busy={busy}
              pending={pending}
              elapsed={elapsed}
              level={level}
              ready={ready}
              cloud={cloud}
              activeProvider={activeProvider}
              activeModelLabel={activeModelLabel}
              maxHostedSecs={maxHostedSecs}
              query={query}
              onQueryChange={setQuery}
              onCopy={copy}
              onDelete={(id) => setNotes(notes.filter((n) => n.id !== id))}
              onToggleDictate={() => toggle(false, false)}
              onImportWav={() =>
                run("Reading media", async () => {
                  meetingRef.current = false;
                  autoRef.current = false;
                  targetAppRef.current = "";
                  const raw = await invoke<StagedInfo | number | null>(
                    "import_wav",
                  );
                  if (raw) {
                    const info: StagedInfo =
                      typeof raw === "number"
                        ? { seconds: raw, hasVideo: false }
                        : raw;
                    await convert(info);
                  }
                })
              }
              onConfirmUpload={() =>
                pending && run("Transcribing", () => convert(pending, cloud), true)
              }
              onDiscard={() =>
                run("Discarding", async () => {
                  await invoke("discard");
                  setPending(null);
                  setElapsed(0);
                })
              }
              onOpenSettings={() => navigate("Settings")}
              modelDisplayName={(id) => modelName(id, customApi)}
            />
          )}

          {/* ==============================================================
              MEETINGS PAGE (Inline Video + Interactive Waveform + Picker)
             ============================================================== */}
          {page === "Meetings" && (
            <>
              <section className="studio">
                <div className="row">
                  <span className="eyebrow">
                    {recording
                      ? recordScreen && canFilm
                        ? "Recording screen & audio"
                        : "Recording meeting"
                      : busy || (pending ? "Meeting clip ready" : "Meeting studio")}
                  </span>
                  <span className="timer">
                    {clock(pending?.seconds || elapsed)}
                  </span>
                </div>

                {recording ? (
                  <div className="wave">
                    {level.map((v, i) => (
                      <b
                        key={i}
                        style={{ height: Math.min(100, 8 + v * 300) + "%" }}
                      />
                    ))}
                  </div>
                ) : (
                  <p>
                    {pending && cloud && pending.seconds > maxHostedSecs
                      ? `This recording exceeds the hosted size limit for ${activeProvider}. Select a local model in Settings to transcribe it.`
                      : pending && cloud
                        ? `Send this meeting recording to ${activeModelLabel}? Audio leaves this device.`
                        : "Record meetings with inline audio/video playback, waveform seeking, and AI summaries. Always get consent before recording."}
                  </p>
                )}

                {!recording && !pending && (
                  <>
                    <div className="actions">
                      {hw && (
                        <label className="check">
                          <input
                            type="checkbox"
                            checked={captureSystemAudio}
                            onChange={() =>
                              setCaptureSystemAudio(!captureSystemAudio)
                            }
                          />
                          Include system audio (Zoom, Teams, browser)
                        </label>
                      )}
                      <label className="check">
                        <input
                          type="checkbox"
                          checked={recordScreen && canFilm}
                          disabled={!canFilm}
                          onChange={() => setRecordScreen(!recordScreen)}
                        />
                        <Video /> Record screen / app video
                        {!canFilm && (
                          <small>
                            {hw?.engines?.toggleCommand
                              ? "(not on Wayland yet)"
                              : "(install FFmpeg to enable)"}
                          </small>
                        )}
                      </label>
                    </div>

                    {mac && permissions && !permissions.screen && (recordScreen || captureSystemAudio) && (
                      <MacPermissions state={permissions} only="screen" />
                    )}

                    {recordScreen && canFilm && (
                      <div className="capture-picker">
                        <div className="row">
                          <div className="seg-tabs" role="tablist">
                            {(
                              [
                                ["all", "All"],
                                ["screens", "Screens"],
                                ["apps", "Active apps"],
                              ] as const
                            ).map(([tab, label]) => (
                              <button
                                key={tab}
                                role="tab"
                                aria-selected={captureFilter === tab}
                                onClick={() => setCaptureFilter(tab)}
                              >
                                {label}
                              </button>
                            ))}
                          </div>
                          <button
                            className="small-btn"
                            disabled={loadingTargets}
                            onClick={refreshCaptureTargets}
                          >
                            <RefreshCw />{" "}
                            {loadingTargets ? "Refreshing…" : "Refresh previews"}
                          </button>
                        </div>

                        {selectedCapture && (
                          <div className="capture-selected-bar">
                            {selectedCapture.preview && (
                              <img
                                src={selectedCapture.preview}
                                alt={selectedCapture.label}
                              />
                            )}
                            <div className="capture-meta">
                              <strong>
                                Ready to capture: {selectedCapture.label}
                              </strong>
                              <small>{selectedCapture.subtitle}</small>
                            </div>
                          </div>
                        )}

                        {!visibleCaptureTargets.length ? (
                          <small>
                            {loadingTargets
                              ? "Scanning screens and active app windows…"
                              : captureFilter === "apps"
                                ? "No active visible app panels found. Open an app window and click Refresh previews."
                                : "No screens detected."}
                          </small>
                        ) : (
                          <div className="capture-grid">
                            {visibleCaptureTargets.map((target) => (
                              <button
                                key={target.id}
                                className="capture-card"
                                aria-pressed={selectedCapture?.id === target.id}
                                onClick={() => setCaptureTargetId(target.id)}
                              >
                                <div className="capture-thumb">
                                  {target.preview ? (
                                    <img
                                      src={target.preview}
                                      alt={target.label}
                                    />
                                  ) : (
                                    <Monitor />
                                  )}
                                </div>
                                <div className="capture-meta">
                                  <strong title={target.label}>
                                    {target.label}
                                  </strong>
                                  <small>{target.subtitle}</small>
                                </div>
                              </button>
                            ))}
                          </div>
                        )}
                      </div>
                    )}
                  </>
                )}

                <div className="actions">
                  {busy ? (
                    <strong role="status">{busy}…</strong>
                  ) : pending ? (
                    <>
                      <button
                        className="primary"
                        disabled={
                          !ready || (cloud && pending.seconds > maxHostedSecs)
                        }
                        onClick={() =>
                          run(
                            "Transcribing meeting",
                            () => convert(pending, cloud),
                            true,
                          )
                        }
                      >
                        {cloud ? `Send to ${activeProvider}` : "Transcribe locally"}
                      </button>
                      <button
                        onClick={() =>
                          run("Discarding", async () => {
                            await invoke("discard");
                            setPending(null);
                            setElapsed(0);
                          })
                        }
                      >
                        Discard
                      </button>
                    </>
                  ) : !ready ? (
                    <button
                      className="primary"
                      onClick={() => navigate("Settings")}
                    >
                      Set up transcription <ArrowRight />
                    </button>
                  ) : (
                    <>
                      <button
                        className={recording ? "stop" : "primary"}
                        onClick={() => toggle(false, true)}
                      >
                        {recording ? (
                          <>
                            <Square /> Stop recording
                          </>
                        ) : (
                          <>
                            <Headphones /> Record meeting
                          </>
                        )}
                      </button>
                      {!recording && (
                        <button
                          onClick={() =>
                            run("Importing meeting media", async () => {
                              meetingRef.current = true;
                              autoRef.current = false;
                              const raw = await invoke<
                                StagedInfo | number | null
                              >("import_wav");
                              if (raw) {
                                const info: StagedInfo =
                                  typeof raw === "number"
                                    ? { seconds: raw, hasVideo: false }
                                    : raw;
                                await convert(info);
                              }
                            })
                          }
                        >
                          <Upload /> Import audio / video
                        </button>
                      )}
                    </>
                  )}
                </div>
              </section>

              <div className="row">
                <h2>Recordings · {meetingsList.length}</h2>
                <label className="search">
                  <Search />
                  <input
                    aria-label="Search meetings"
                    placeholder="Search meetings"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                  />
                </label>
              </div>

              {!meetingsList.length ? (
                <div className="empty">
                  <Headphones />
                  <h3>
                    {query ? "No matching meetings" : "No meetings recorded yet"}
                  </h3>
                  <p>
                    Recorded audio, optional screen video, transcripts, and
                    summaries stay in your local library.
                  </p>
                </div>
              ) : (
                <>
                  <div className="picker-row">
                    <select
                      className="picker-select"
                      aria-label="Choose meeting recording"
                      value={activeMeeting?.id || ""}
                      onChange={(e) => {
                        setSelectedMeeting(e.target.value);
                        setRemoveId("");
                      }}
                    >
                      {meetingsList.map((m, i) => (
                        <option key={m.id} value={m.id}>
                          {i + 1} of {meetingsList.length} ·{" "}
                          {new Date(m.date).toLocaleString()} ({clock(m.seconds)}
                          {m.video ? " · Video" : ""})
                        </option>
                      ))}
                    </select>
                    <small>
                      {activeMeeting?.modelLabel ||
                        modelName(activeMeeting?.model || "", customApi)}
                    </small>
                  </div>

                  {activeMeeting && (
                    <article>
                      <MeetingPlayer
                        id={activeMeeting.id}
                        hasVideo={activeMeeting.video}
                        fallbackDuration={activeMeeting.seconds}
                      />

                      <div className="row">
                        <div className="seg-tabs" role="tablist">
                          <button
                            role="tab"
                            aria-selected={meetingTab === "transcript"}
                            onClick={() => setMeetingTab("transcript")}
                          >
                            Transcript
                          </button>
                          <button
                            role="tab"
                            aria-selected={meetingTab === "summary"}
                            onClick={() => setMeetingTab("summary")}
                          >
                            Summary
                          </button>
                          {activeMeeting.raw && (
                            <button
                              role="tab"
                              aria-selected={meetingTab === "raw"}
                              onClick={() => setMeetingTab("raw")}
                            >
                              Original
                            </button>
                          )}
                        </div>

                        <div className="actions">
                          <button
                            className="small-btn"
                            onClick={() =>
                              copy(
                                meetingTab === "summary"
                                  ? activeMeeting.summary || activeMeeting.text
                                  : meetingTab === "raw"
                                    ? activeMeeting.raw || activeMeeting.text
                                    : activeMeeting.text,
                              )
                            }
                          >
                            <Copy /> Copy
                          </button>
                          <button
                            className="small-btn"
                            disabled={active}
                            onClick={() => summarizeMeeting(activeMeeting)}
                          >
                            <Sparkles />
                            {activeMeeting.summary
                              ? "Rewrite summary"
                              : "Summarize"}
                          </button>
                          <button
                            className="small-btn"
                            onClick={() =>
                              invoke("reveal_recording", {
                                id: activeMeeting.id,
                              }).catch((e) => setError(String(e)))
                            }
                          >
                            <FolderOpen /> Folder
                          </button>
                          <button
                            className="small-btn"
                            disabled={active}
                            onClick={() => setRemoveId(activeMeeting.id)}
                          >
                            <Trash2 /> Delete
                          </button>
                        </div>
                      </div>

                      {removeId === activeMeeting.id && (
                        <div className="actions">
                          <small>
                            Delete this recording and transcript permanently?
                          </small>
                          <button
                            className="small-btn"
                            onClick={() => setRemoveId("")}
                          >
                            Cancel
                          </button>
                          <button
                            className="stop small-btn"
                            onClick={() =>
                              run("Deleting meeting", async () => {
                                await invoke("remove_audio", {
                                  id: activeMeeting.id,
                                });
                                setNotes(
                                  notes.filter((n) => n.id !== activeMeeting.id),
                                );
                                setRemoveId("");
                              })
                            }
                          >
                            Delete
                          </button>
                        </div>
                      )}

                      <div className="transcript" dir="auto">
                        {meetingTab === "summary"
                          ? activeMeeting.summary ||
                            "No summary yet. Click Summarize above to generate structured key points, decisions, and action items."
                          : meetingTab === "raw"
                            ? activeMeeting.raw || activeMeeting.text
                            : activeMeeting.text}
                      </div>
                    </article>
                  )}
                </>
              )}
            </>
          )}

          {/* ==============================================================
              DICTIONARY PAGE (Suggestions on Top + Yes/No + Fly Animation)
             ============================================================== */}
          {page === "Dictionary" && (
            <div className="dict-wrap">
              <div className="row">
                <p>
                  Teach WhisperLM your names, product terms, and Arabic/English
                  vocabulary. Newest terms get highest priority.
                </p>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={suggestEnabled}
                    onChange={() => setSuggestEnabled(!suggestEnabled)}
                  />
                  Suggest repeated words
                </label>
              </div>

              {suggestion ? (
                <section className="choice suggest-card">
                  <div>
                    <small>
                      Suggested from your transcripts · {allSuggestions.length}{" "}
                      waiting
                    </small>
                    <h3>{suggestion}</h3>
                  </div>
                  <div className="actions">
                    <button
                      onClick={() => setIgnored([...ignored, suggestion])}
                    >
                      No
                    </button>
                    <button
                      className="primary"
                      onClick={() => addWord(suggestion, true)}
                    >
                      Yes
                    </button>
                  </div>
                </section>
              ) : (
                <section className="choice">
                  <div>
                    <small>Suggestions</small>
                    <p>
                      {suggestEnabled
                        ? "All caught up — repeated names or technical words from your dictations will appear here."
                        : "Suggestions are turned off."}
                    </p>
                  </div>
                  {ignored.length > 0 && (
                    <button
                      className="small-btn"
                      onClick={() => {
                        setIgnored([]);
                        notify("Dismissed suggestions restored");
                      }}
                    >
                      Reset dismissed ({ignored.length})
                    </button>
                  )}
                </section>
              )}

              {flyingWord && (
                <div className="fly-chip" aria-hidden="true">
                  <Check /> Added "{flyingWord}" to top
                </div>
              )}

              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  addWord(word, true);
                }}
              >
                <input
                  aria-label="New word"
                  placeholder="Add a name, acronym, or phrase"
                  maxLength={100}
                  value={word}
                  onChange={(e) => setWord(e.target.value)}
                />
                <button className="primary" disabled={!word.trim()}>
                  <Plus /> Add
                </button>
              </form>

              <h2>Your words · {words.length}</h2>
              {!words.length && (
                <div className="empty">
                  <BookOpen />
                  <h3>No custom words yet</h3>
                  <p>
                    Add names, brands, or specialized terms you say often so
                    transcription spells them accurately every time.
                  </p>
                </div>
              )}

              {words.map((w) => (
                <article
                  className={
                    "term " + (recentWord === w ? "just-added" : "")
                  }
                  key={w}
                >
                  <strong dir="auto">{w}</strong>
                  <button
                    className="icon-btn"
                    aria-label={"Remove " + w}
                    onClick={() => setWords(words.filter((x) => x !== w))}
                  >
                    <X />
                  </button>
                </article>
              ))}
            </div>
          )}

          {/* ==============================================================
              SETTINGS PAGE
             ============================================================== */}
          {page === "Settings" && hw && (
            <>
              <section className="spec">
                <Monitor />
                <div>
                  <strong>
                    {mac ? "macOS" : linux ? "Linux" : "Windows"} ·{" "}
                    {mac && hw.arch === "aarch64" ? "Apple chip" : hw.arch}
                  </strong>
                  <p>
                    {gb(hw.ram)} RAM · {hw.cores} logical cores · {gb(hw.free)}{" "}
                    free disk
                    {hw.engines?.gpuName ? ` · GPU: ${hw.engines.gpuName}` : ""}
                    {hw.engines?.vulkanServer
                      ? engineStatus?.whisperState === "ready"
                        ? " (Vulkan warm)"
                        : engineStatus?.whisperState === "starting"
                          ? " (warming GPU…)"
                          : " (Vulkan ready)"
                      : hw.engines?.metal
                        ? " (Metal)"
                        : ""}
                    {hw.engines?.qwen ? " · Qwen 3 4B" : ""}
                    {hw.engines?.ffmpeg ? " · FFmpeg" : ""}
                  </p>
                </div>
              </section>

              {/* ---- Prominent Launch at Startup Card ---- */}
              {startupStatus?.supported && (
                <section
                  className={
                    "card-row startup-card " +
                    (startupStatus.enabled
                      ? "startup-on"
                      : startupStatus.blockedByOs
                        ? "startup-blocked"
                        : "startup-off")
                  }
                >
                  <div>
                    <div className="model-head">
                      <Power />
                      <strong>Launch with computer</strong>
                      <span
                        className={
                          "status-pill " +
                          (startupStatus.enabled
                            ? "pill-good"
                            : startupStatus.blockedByOs
                              ? "pill-bad"
                              : "pill-warn")
                        }
                      >
                        {startupStatus.enabled
                          ? "On · Starts in background"
                          : startupStatus.blockedByOs
                            ? "Blocked in Windows Startup Apps"
                            : "Off · Not starting automatically"}
                      </span>
                    </div>
                    <p>{startupStatus.detail}</p>
                  </div>
                  <div className="actions">
                    {startupStatus.blockedByOs && !mac && !linux && (
                      <button
                        className="small-btn"
                        onClick={() =>
                          invoke("open_startup_settings").catch(() => {})
                        }
                      >
                        Windows Startup Apps
                      </button>
                    )}
                    <button
                      className={startupStatus.enabled ? "" : "primary"}
                      disabled={active}
                      onClick={() => {
                        localStorage.setItem("startupInitialized", "1");
                        const next = !startupStatus.enabled;
                        invoke<StartupStatus>("set_startup_enabled", {
                          enabled: next,
                        })
                          .then((st) => {
                            if (st) setStartupStatus(st);
                            notify(
                              next
                                ? "WhisperLM will start silently when your computer starts"
                                : "Automatic startup turned off",
                            );
                          })
                          .catch((e) => setError(String(e)));
                      }}
                    >
                      {startupStatus.enabled ? "Turn off" : "Turn on"}
                    </button>
                  </div>
                </section>
              )}

              {/* ---- In-App Updates Card ---- */}
              <section
                className={
                  "card-row update-card " + (updateInfo ? "selected" : "")
                }
              >
                <div>
                  <div className="model-head">
                    <RefreshCw />
                    <strong>Updates</strong>
                    <code className="badge">v{hw.version || "0.3.0"}</code>
                    {updateInfo ? (
                      <span className="status-pill pill-good">
                        v{updateInfo.version} available
                      </span>
                    ) : updateChecked ? (
                      <span className="status-pill pill-good">Up to date</span>
                    ) : null}
                  </div>
                  <p>
                    {updateInfo
                      ? `WhisperLM v${updateInfo.version} is ready to install while keeping your models, dictionary, and history intact.`
                      : "Checks automatically on every launch and periodically in the background."}
                  </p>
                </div>
                <div className="actions">
                  {updateInfo ? (
                    <>
                      <button
                        className="primary"
                        disabled={active || updateProgress !== null}
                        onClick={() => applyUpdate(updateInfo)}
                      >
                        <Download />
                        {updateProgress !== null
                          ? `Updating ${updateProgress}%`
                          : `Update to v${updateInfo.version}`}
                      </button>
                      <button
                        className="small-btn"
                        disabled={updateProgress !== null}
                        onClick={() =>
                          invoke("open_release_page", {
                            url: updateInfo.htmlUrl,
                          }).catch(() => {})
                        }
                      >
                        Release notes
                      </button>
                    </>
                  ) : (
                    <button
                      disabled={checkingUpdate || active}
                      onClick={() => checkForUpdates(true)}
                    >
                      <RefreshCw />
                      {checkingUpdate ? "Checking…" : "Check for updates"}
                    </button>
                  )}
                </div>
              </section>

              {mac && permissions && <MacPermissions state={permissions} />}

              {/* ---- Local Vulkan GPU Models (when installed on Windows) ---- */}
              {(hw.engines?.vulkan || hw.engines?.vulkanLarge) && (
                <>
                  <h2>
                    <Cpu /> Local GPU Transcription (Vulkan)
                  </h2>
                  <p>
                    Uses the speech models from your older WhisperLM. No extra
                    download needed.
                  </p>
                  {hw.engines.vulkan && (
                    <section
                      className={
                        "choice " + (model === "vulkan" ? "selected" : "")
                      }
                    >
                      <div>
                        <div className="model-head">
                          <strong>Whisper Large v3 Turbo · Vulkan GPU</strong>
                          <code className="badge">ggml-large-v3-turbo.bin</code>
                          <em className="rec-tag">Fastest on this PC</em>
                        </div>
                        <p>
                          Runs on your graphics card, so the rest of the
                          computer stays smooth.
                        </p>
                      </div>
                      <button
                        disabled={active || model === "vulkan"}
                        onClick={() => choose("vulkan")}
                      >
                        {model === "vulkan" ? (
                          <>
                            <Check /> Active
                          </>
                        ) : (
                          "Use"
                        )}
                      </button>
                    </section>
                  )}
                  {hw.engines.vulkanLarge && (
                    <section
                      className={
                        "choice " +
                        (model === "vulkan-large" ? "selected" : "")
                      }
                    >
                      <div>
                        <div className="model-head">
                          <strong>Whisper Large v3 · Vulkan GPU</strong>
                          <code className="badge">ggml-large-v3.bin</code>
                        </div>
                        <p>
                          Full Whisper Large v3 model accelerated via Vulkan GPU.
                        </p>
                      </div>
                      <button
                        disabled={active || model === "vulkan-large"}
                        onClick={() => choose("vulkan-large")}
                      >
                        {model === "vulkan-large" ? (
                          <>
                            <Check /> Active
                          </>
                        ) : (
                          "Use"
                        )}
                      </button>
                    </section>
                  )}
                </>
              )}

              {/* ---- Portable Local Whisper Models (GPU-accelerated if Vulkan server present, else CPU) ---- */}
              <h2>
                {hw.engines?.vulkanServer
                  ? "Additional Local Whisper Models (Vulkan GPU accelerated)"
                  : hw.engines?.metal
                    ? "Speech models on this Mac"
                    : linux
                      ? "Speech models on this computer"
                      : "Local CPU Transcription (Windows & macOS)"}
              </h2>
              <p>
                {hw.engines?.vulkanServer
                  ? `Your ${hw.engines.gpuName || "Vulkan GPU"} runs these models, so the rest of the computer stays smooth.`
                  : hw.engines?.metal
                    ? `They run offline on your ${hw.engines.gpuName || "Apple chip"}'s graphics part. Bigger models get names and accents right more often.`
                    : "Portable multilingual Whisper models that run offline on almost any CPU with no dedicated GPU required. Allow 100 MB of extra free disk space beyond the model size."}
              </p>

              {!recommended && !hw.engines?.vulkan && (
                <p className="error">
                  Local disk or memory is tight. Free up space, choose Whisper
                  Tiny, or select an optional cloud / custom API below.
                </p>
              )}

              <div className="actions">
                <button
                  disabled={active}
                  onClick={() =>
                    run("Importing model", async () => {
                      setProgress(0);
                      const id = await invoke<string | null>("import_model");
                      if (id) {
                        await load();
                        choose(id);
                      }
                    })
                  }
                >
                  <Upload />
                  {busy === "Importing model"
                    ? "Verifying " + progress + "%"
                    : "Import local GGML .bin"}
                </button>
                <small>
                  Verifies SHA-256 checksum and copies into the app library.
                </small>
              </div>

              {hw.models.map((m) => {
                const installed = hw.ready.includes(m.id);
                const selected = model === m.id;
                const fits = hw.free >= m.bytes + 1e8;
                const title = m.name || modelName(m.id);
                const code = m.file || modelCode(m.id);
                return (
                  <section
                    className={"choice " + (selected ? "selected" : "")}
                    key={m.id}
                  >
                    <div>
                      <div className="model-head">
                        <strong>{title}</strong>
                        <code className="badge">{code}</code>
                        {recommended === m.id && (
                          <em className="rec-tag">Recommended</em>
                        )}
                      </div>
                      <p>
                        {mb(m.bytes)} download · {m.ram} GB RAM suggested
                        {m.note ? " · " + m.note : ""}
                        {slowHere(m, hw)
                          ? " · Slow here: no graphics card found, so it runs on the processor"
                          : ""}
                        {!fits && !installed ? " · Low disk space" : ""}
                      </p>
                    </div>
                    <div className="actions">
                      <button
                        disabled={
                          active ||
                          (selected && installed) ||
                          (!fits && !installed)
                        }
                        onClick={() =>
                          run("Downloading " + title, async () => {
                            if (!installed) {
                              setProgress(0);
                              await invoke("download", { id: m.id });
                              await load();
                            }
                            choose(m.id);
                          })
                        }
                      >
                        {installed ? (
                          selected ? (
                            <>
                              <Check /> Active
                            </>
                          ) : (
                            "Use"
                          )
                        ) : busy === "Downloading " + title ? (
                          progress + "%"
                        ) : (
                          <>
                            <Download /> Download
                          </>
                        )}
                      </button>
                      {installed && !selected && (
                        <button
                          className="small-btn"
                          title="Delete downloaded model"
                          disabled={active}
                          onClick={() =>
                            run("Removing model", async () => {
                              await invoke("delete_model", { id: m.id });
                              await load();
                            })
                          }
                        >
                          <Trash2 />
                        </button>
                      )}
                    </div>
                  </section>
                );
              })}

              {mac && hw.engines?.qwenEngine && hw.textModel && (
                <>
                  <h2>Clean-up and meeting summaries on this Mac</h2>
                  <p>
                    Tidies up what you said and writes meeting summaries,
                    offline. Without it, use your own API key below.
                  </p>
                  <section
                    className={
                      "choice " +
                      (hw.textReady && cleanupCfg.provider === "qwen"
                        ? "selected"
                        : "")
                    }
                  >
                    <div>
                      <div className="model-head">
                        <strong>{hw.textModel.name}</strong>
                        <code className="badge">{hw.textModel.file}</code>
                      </div>
                      <p>
                        {(hw.textModel.bytes / 1e9).toFixed(1)} GB download ·{" "}
                        {hw.textModel.ram} GB RAM suggested
                      </p>
                    </div>
                    <div className="actions">
                      <button
                        disabled={
                          active ||
                          (!hw.textReady &&
                            hw.free < hw.textModel.bytes + 1e8)
                        }
                        onClick={() =>
                          run("Downloading the text model", async () => {
                            if (!hw.textReady) {
                              setProgress(0);
                              await invoke("download", { id: "qwen" });
                              await load();
                            }
                            setCleanupCfg({
                              ...cleanupCfg,
                              provider:
                                hw.textReady && cleanupCfg.provider === "qwen"
                                  ? "off"
                                  : "qwen",
                            });
                          })
                        }
                      >
                        {busy === "Downloading the text model" ? (
                          progress + "%"
                        ) : !hw.textReady ? (
                          <>
                            <Download /> Download
                          </>
                        ) : cleanupCfg.provider === "qwen" ? (
                          "Turn off"
                        ) : (
                          "Turn on"
                        )}
                      </button>
                      {hw.textReady && cleanupCfg.provider !== "qwen" && (
                        <button
                          className="small-btn"
                          title="Delete downloaded model"
                          disabled={active}
                          onClick={() =>
                            run("Removing model", async () => {
                              await invoke("delete_model", { id: "qwen" });
                              await load();
                            })
                          }
                        >
                          <Trash2 />
                        </button>
                      )}
                    </div>
                  </section>
                </>
              )}

              {/* ---- Hosted Cloud & Bring-Your-Own Custom APIs ---- */}
              <h2>
                <Globe /> Cloud & Custom Transcription APIs
              </h2>
              <p>
                Optional external speech-to-text APIs. You approve each upload
                before audio leaves your device, and API keys stay in memory for
                the current session only.
              </p>

              {HOSTED_MODELS.map((opt) => {
                const selected = model === opt.id;
                const slot = keySlotFor(opt.id);
                return (
                  <section
                    key={opt.id}
                    className={"card-stack " + (selected ? "selected" : "")}
                  >
                    <div className="choice" style={{ padding: 0, border: "none", background: "none", boxShadow: "none" }}>
                      <div>
                        <div className="model-head">
                          <strong>{opt.title}</strong>
                          <code className="badge">{opt.apiModel}</code>
                        </div>
                        <p>{opt.note}</p>
                      </div>
                      <button
                        disabled={active || selected}
                        onClick={() => choose(opt.id)}
                      >
                        {selected ? (
                          <>
                            <Check /> Selected
                          </>
                        ) : opt.id === "groq-large" ? (
                          "Use Groq Large"
                        ) : opt.id === "gemini" ? (
                          "Use Gemini"
                        ) : (
                          `Use ${opt.provider}`
                        )}
                      </button>
                    </div>
                    {selected && (
                      <input
                        className="wide"
                        type="password"
                        autoComplete="off"
                        placeholder={opt.keyLabel}
                        aria-label={opt.keyLabel}
                        value={apiKeys[slot] || ""}
                        onChange={(e) =>
                          setApiKeys((prev) => ({
                            ...prev,
                            [slot]: e.target.value,
                          }))
                        }
                      />
                    )}
                  </section>
                );
              })}

              {/* ---- Bring Your Own Custom API ---- */}
              <section
                className={"card-stack " + (model === "custom" ? "selected" : "")}
              >
                <div className="choice" style={{ padding: 0, border: "none", background: "none", boxShadow: "none" }}>
                  <div>
                    <div className="model-head">
                      <strong>
                        {customApi.label.trim() || "Custom API"} · Bring Your Own API
                      </strong>
                      <code className="badge">
                        {customApi.model.trim() || "any model"}
                      </code>
                    </div>
                    <p>
                      Connect any OpenAI-compatible audio API (Fireworks,
                      Together, DeepInfra, Mistral, local whisper-server),
                      Google Gemini model, or Deepgram endpoint.
                    </p>
                  </div>
                  <button
                    disabled={active || model === "custom"}
                    onClick={() => choose("custom")}
                  >
                    {model === "custom" ? (
                      <>
                        <Check /> Selected
                      </>
                    ) : (
                      "Use Custom API"
                    )}
                  </button>
                </div>

                {model === "custom" && (
                  <div className="card-stack">
                    <div className="actions">
                      <small>Quick presets:</small>
                      {CUSTOM_API_PRESETS.map((p) => (
                        <button
                          key={p.name}
                          className="small-btn"
                          onClick={() =>
                            setCustomApi({
                              label: p.name,
                              format: p.format,
                              endpoint: p.endpoint,
                              model: p.model,
                              headerName: p.headerName || "",
                            })
                          }
                        >
                          {p.name}
                        </button>
                      ))}
                    </div>

                    <div className="field-grid">
                      <div className="field-group">
                        <label htmlFor="custom-label">Provider name</label>
                        <input
                          id="custom-label"
                          placeholder="e.g. Fireworks, Local Server"
                          value={customApi.label}
                          onChange={(e) =>
                            setCustomApi({ ...customApi, label: e.target.value })
                          }
                        />
                      </div>
                      <div className="field-group">
                        <label htmlFor="custom-format">API format</label>
                        <select
                          id="custom-format"
                          value={customApi.format}
                          onChange={(e) =>
                            setCustomApi({
                              ...customApi,
                              format: e.target.value as CustomApiFormat,
                            })
                          }
                        >
                          <option value="openai">
                            OpenAI-compatible (/audio/transcriptions)
                          </option>
                          <option value="gemini">
                            Google Gemini (generateContent)
                          </option>
                          <option value="deepgram">
                            Deepgram (/v1/listen)
                          </option>
                        </select>
                      </div>
                      <div className="field-group">
                        <label htmlFor="custom-endpoint">Endpoint URL</label>
                        <input
                          id="custom-endpoint"
                          placeholder="https://api.example.com/v1/audio/transcriptions"
                          value={customApi.endpoint}
                          onChange={(e) =>
                            setCustomApi({
                              ...customApi,
                              endpoint: e.target.value,
                            })
                          }
                        />
                      </div>
                      <div className="field-group">
                        <label htmlFor="custom-model">
                          Transcription model ID
                        </label>
                        <input
                          id="custom-model"
                          placeholder="e.g. whisper-v3-turbo, nova-3, gemini-3.8-flash"
                          value={customApi.model}
                          onChange={(e) =>
                            setCustomApi({ ...customApi, model: e.target.value })
                          }
                        />
                      </div>
                      <div className="field-group">
                        <label htmlFor="custom-key">
                          API key{" "}
                          {isLocalCustomEndpoint(customApi)
                            ? "(optional for localhost)"
                            : "(session only)"}
                        </label>
                        <input
                          id="custom-key"
                          type="password"
                          autoComplete="off"
                          placeholder="Enter API key"
                          value={apiKeys.custom || ""}
                          onChange={(e) =>
                            setApiKeys((prev) => ({
                              ...prev,
                              custom: e.target.value,
                            }))
                          }
                        />
                      </div>
                      <div className="field-group">
                        <label htmlFor="custom-header">
                          Custom auth header (optional)
                        </label>
                        <input
                          id="custom-header"
                          placeholder="Leave blank for Bearer token (e.g. api-key)"
                          value={customApi.headerName}
                          onChange={(e) =>
                            setCustomApi({
                              ...customApi,
                              headerName: e.target.value,
                            })
                          }
                        />
                      </div>
                    </div>
                  </div>
                )}
              </section>

              {/* ---- Language & AI Text Cleanup ---- */}
              <h2>Language & AI Cleanup</h2>
              <section className="card-stack">
                <div className="field-grid">
                  <div className="field-group">
                    <label htmlFor="lang">Spoken language</label>
                    <select
                      id="lang"
                      value={language}
                      onChange={(e) => setLanguage(e.target.value)}
                    >
                      <option value="auto">Auto-detect (English + Arabic)</option>
                      <option value="en">English only</option>
                      <option value="ar">Arabic</option>
                    </select>
                  </div>
                  {language !== "en" && (
                    <div className="field-group">
                      <label htmlFor="ar-mode">Arabic output style</label>
                      <select
                        id="ar-mode"
                        value={arabicMode}
                        onChange={(e) => setArabicMode(e.target.value)}
                      >
                        <option value="arabic_script">
                          Arabic script (السلام عليكم)
                        </option>
                        <option value="transliterated">
                          Latin transliteration (Assalamu Alaikum)
                        </option>
                      </select>
                    </div>
                  )}
                  <div className="field-group">
                    <label htmlFor="cleanup-engine">
                      AI text cleanup & meeting summaries
                    </label>
                    <select
                      id="cleanup-engine"
                      value={cleanupCfg.provider}
                      onChange={(e) =>
                        setCleanupCfg({
                          ...cleanupCfg,
                          provider: e.target.value as CleanupProvider,
                        })
                      }
                    >
                      <option value="off">Off (raw transcript only)</option>
                      {hw.engines?.qwen && (
                        <option value="qwen">
                          {mac
                            ? "Qwen 3 4B on this Mac (offline)"
                            : "Local Qwen 3 4B · Vulkan (offline)"}
                        </option>
                      )}
                      <option value="gemini">
                        Google Gemini · gemini-3.8-flash
                      </option>
                      <option value="openai">OpenAI · gpt-4.1-mini</option>
                      <option value="groq">Groq · llama-3.3-70b-versatile</option>
                      <option value="custom">Custom Chat / Gemini API</option>
                    </select>
                  </div>
                </div>

                {cleanupCfg.provider !== "off" && cleanupCfg.provider !== "qwen" && (
                  <div className="field-grid">
                    {cleanupCfg.provider === "custom" && (
                      <>
                        <div className="field-group">
                          <label htmlFor="cleanup-ep">Chat API endpoint</label>
                          <input
                            id="cleanup-ep"
                            placeholder="https://api.example.com/v1/chat/completions"
                            value={cleanupCfg.endpoint}
                            onChange={(e) =>
                              setCleanupCfg({
                                ...cleanupCfg,
                                endpoint: e.target.value,
                              })
                            }
                          />
                        </div>
                        <div className="field-group">
                          <label htmlFor="cleanup-model">LLM model ID</label>
                          <input
                            id="cleanup-model"
                            placeholder="e.g. llama-3.3-70b, gpt-4.1-mini"
                            value={cleanupCfg.model}
                            onChange={(e) =>
                              setCleanupCfg({
                                ...cleanupCfg,
                                model: e.target.value,
                              })
                            }
                          />
                        </div>
                      </>
                    )}
                    <div className="field-group">
                      <label htmlFor="cleanup-key">
                        Cleanup API key (optional if already entered above)
                      </label>
                      <input
                        id="cleanup-key"
                        type="password"
                        autoComplete="off"
                        placeholder="Reuses provider key above if blank"
                        value={cleanupKey}
                        onChange={(e) => setCleanupKey(e.target.value)}
                      />
                    </div>
                  </div>
                )}
              </section>

              <button
                className="primary"
                disabled={!ready || active}
                onClick={() =>
                  navigate(
                    pending && meetingRef.current ? "Meetings" : "Home",
                  )
                }
              >
                {pending ? "Return to clip" : "Go to Home"} <ArrowRight />
              </button>

              {/* ---- Floating Dock, Hotkeys & Audio ---- */}
              <h2>
                <PanelBottom /> Floating Bar, Background & Hotkeys
              </h2>
              <section className="card-stack">
                <div className="row">
                  <div>
                    <strong>Floating activation bar</strong>
                    <p>
                      Works in the background from the system tray even when
                      hidden, or fade its resting opacity all the way to 0% so
                      it stays invisible until you dictate.
                    </p>
                  </div>
                  <div className="actions">
                    {(
                      [
                        ["bottom", "Bottom"],
                        ["right", "Right edge"],
                        ["off", "Hidden (background)"],
                      ] as const
                    ).map(([pos, label]) => (
                      <button
                        key={pos}
                        className="small-btn"
                        aria-pressed={dockPos === pos}
                        onClick={() => setDockPos(pos)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>

                {dockPos !== "off" && (
                  <div className="dock-tuning">
                    <div className="opacity-row">
                      <label htmlFor="dock-opacity">
                        <strong>Resting bar opacity</strong>
                        <small>
                          {dockIdleOpacity === 0
                            ? "0% — invisible & click-through until you dictate"
                            : `${dockIdleOpacity}%`}
                        </small>
                      </label>
                      <input
                        id="dock-opacity"
                        className="opacity-slider"
                        type="range"
                        min={0}
                        max={100}
                        step={5}
                        aria-label="Resting bar opacity"
                        value={dockIdleOpacity}
                        onChange={(e) =>
                          setDockIdleOpacity(Number(e.target.value))
                        }
                      />
                    </div>
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={dockHoverButtons}
                        onChange={() => setDockHoverButtons(!dockHoverButtons)}
                      />
                      Show Mic & Record buttons on hover
                    </label>
                  </div>
                )}

                <div className="field-grid">
                  <div className="field-group">
                    <label htmlFor="hold-hk">Hold-to-dictate shortcut</label>
                    <select
                      id="hold-hk"
                      value={holdHotkey}
                      disabled={active}
                      onChange={(e) => setHoldHotkey(e.target.value)}
                    >
                      {holdPresets.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.label}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div className="field-group">
                    <label htmlFor="toggle-hk">Toggle dictation shortcut</label>
                    <select
                      id="toggle-hk"
                      value={toggleHotkey}
                      disabled={active}
                      onChange={(e) => setToggleHotkey(e.target.value)}
                    >
                      {togglePresets.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.label}
                        </option>
                      ))}
                    </select>
                  </div>

                  {hw.engines?.toggleCommand && (
                    <div className="field-group">
                      <p>
                        Your desktop uses Wayland, where apps can't listen for
                        keys. In your system's keyboard settings, add a custom
                        shortcut that runs this command. Press it once to start
                        talking and again to stop.
                      </p>
                      <button
                        onClick={() => copy(hw.engines!.toggleCommand!)}
                      >
                        Copy the command
                      </button>
                    </div>
                  )}

                  {hw.devices && hw.devices.length > 0 && (
                    <div className="field-group">
                      <label htmlFor="mic-dev">Microphone input</label>
                      <select
                        id="mic-dev"
                        value={inputDevice}
                        disabled={active}
                        onChange={(e) => setInputDevice(e.target.value)}
                      >
                        <option value="">System default microphone</option>
                        {hw.devices.map((d) => (
                          <option key={d} value={d}>
                            {d}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}
                </div>

                <div className="actions">
                  <label className="check">
                    <input
                      type="checkbox"
                      checked={autoPaste}
                      onChange={() => setAutoPaste(!autoPaste)}
                    />
                    Auto-paste into focused app ({mac ? "Command" : "Ctrl"} + V)
                  </label>
                  {autoPaste && (
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={restoreClipboard}
                        onChange={() => setRestoreClipboard(!restoreClipboard)}
                      />
                      Restore prior clipboard after paste
                    </label>
                  )}
                  <label className="check">
                    <input
                      type="checkbox"
                      checked={chimeEnabled}
                      onChange={() => setChimeEnabled(!chimeEnabled)}
                    />
                    Play start / stop chime
                  </label>
                  {!mac && !linux && (
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={muteBackground}
                        onChange={() => setMuteBackground(!muteBackground)}
                      />
                      Mute background sound while dictating
                    </label>
                  )}
                  {!mac && !linux && (
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={caretIndicator}
                        onChange={() => setCaretIndicator(!caretIndicator)}
                      />
                      Show pulsing blue indicator near text cursor
                    </label>
                  )}
                  {!cloud && (
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={liveChunking}
                        onChange={() => setLiveChunking(!liveChunking)}
                      />
                      Pre-transcribe phrases while speaking (faster finish on GPU)
                    </label>
                  )}
                  {!mac && !linux && !cloud && liveChunking && autoPaste && (
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={liveTyping}
                        onChange={() => setLiveTyping(!liveTyping)}
                      />
                      Type finished phrases into field as you pause (beta)
                    </label>
                  )}
                </div>
              </section>

              {/* ---- Appearance (4 Distinct Theme Designs) ---- */}
              <h2>Appearance</h2>
              <div className="theme-grid">
                {THEME_CARDS.map((t) => (
                  <button
                    key={t.id}
                    className="theme-card"
                    aria-pressed={theme === t.id}
                    onClick={() => setTheme(t.id)}
                  >
                    <strong>{t.id}</strong>
                    <small>{t.blurb}</small>
                  </button>
                ))}
              </div>

              {/* ---- Cloud Backup & Legacy Import ---- */}
              <h2>Cloud Backup & Migration</h2>
              <section className="card-stack">
                <p>
                  Sync your history, meeting transcripts, and custom dictionary
                  to Google Drive, OneDrive, Dropbox, iCloud Drive, or any local
                  folder using a conflict-safe JSON backup.
                </p>
                {hw.drives && hw.drives.length > 0 && (
                  <div className="actions">
                    {hw.drives.map((d) => (
                      <button
                        key={d.path}
                        className="small-btn"
                        aria-pressed={backupFolder === d.path}
                        onClick={() => setBackupFolder(d.path)}
                      >
                        {d.name} {d.hasBackup ? "· backup found" : ""}
                      </button>
                    ))}
                  </div>
                )}
                <div className="actions">
                  <button
                    className="small-btn"
                    onClick={() =>
                      invoke<string | null>("choose_backup_folder")
                        .then((dir) => {
                          if (dir) setBackupFolder(dir);
                        })
                        .catch((e) => setError(String(e)))
                    }
                  >
                    <FolderOpen /> Choose folder
                  </button>
                  <button
                    className="primary small-btn"
                    disabled={!backupFolder || active}
                    onClick={() => syncBackupNow()}
                  >
                    <RefreshCw /> Sync backup now
                  </button>
                  {backupFolder && <small>{backupFolder}</small>}
                </div>
                {hw.legacyAvailable && (
                  <div className="actions">
                    <button
                      className="small-btn"
                      disabled={active}
                      onClick={importLegacy}
                    >
                      <Download /> Import dictionary & history from existing
                      WhisperLM
                    </button>
                    <small>Read-only copy — keeps your current install untouched.</small>
                  </div>
                )}
              </section>
            </>
          )}

          {/* ==============================================================
              ABOUT PAGE (Collapsed Buy Me a Coffee, Zero Personal Name)
             ============================================================== */}
          {page === "About" && (
            <>
              <section className="studio">
                <AudioLines />
                <h2>WhisperLM v{hw?.version || "0.3.0"}</h2>
                <p>
                  Fast local-first dictation and meeting notes for Windows,
                  macOS and Linux. Built with Rust, Tauri, whisper.cpp, Vulkan GPU
                  acceleration, and bring-your-own AI APIs.
                </p>
                <div className="actions">
                  {updateInfo ? (
                    <button
                      className="primary small-btn"
                      disabled={active || updateProgress !== null}
                      onClick={() => applyUpdate(updateInfo)}
                    >
                      <Download />
                      {updateProgress !== null
                        ? `Updating ${updateProgress}%`
                        : `Update to v${updateInfo.version}`}
                    </button>
                  ) : (
                    <button
                      className="small-btn"
                      disabled={checkingUpdate || active}
                      onClick={() => checkForUpdates(true)}
                    >
                      <RefreshCw />
                      {checkingUpdate ? "Checking…" : "Check for updates"}
                    </button>
                  )}
                  <button
                    className="small-btn"
                    onClick={() => invoke("quit_app").catch(() => {})}
                  >
                    <Power /> Quit WhisperLM
                  </button>
                </div>
              </section>

              <details>
                <summary>
                  <Coffee />
                  Buy me a coffee
                  <ChevronDown />
                </summary>
                <p>Optional support. Choose a currency to reveal its network and address.</p>
                <div className="actions">
                  {coins.map((c) => (
                    <button
                      key={c.symbol}
                      className="small-btn"
                      aria-pressed={c.symbol === coin.symbol}
                      onClick={() => pickCoin(c)}
                    >
                      {c.name}
                    </button>
                  ))}
                </div>
                <p>{coin.note}</p>
                <code className="addr">{coin.address}</code>
                <button
                  className="small-btn"
                  onClick={() => copy(coin.address)}
                >
                  <Copy /> Copy {coin.symbol} address
                </button>
              </details>
            </>
          )}
        </div>
      </main>

      {message && (
        <div role="status" className="toast">
          {message}
        </div>
      )}
    </div>
  );
}

const isDockView =
  typeof location !== "undefined" &&
  new URLSearchParams(location.search).get("view") === "dock";

createRoot(document.getElementById("root")!).render(
  isDockView ? <Dock /> : <App />,
);
