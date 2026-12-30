import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./dock.css";

export type DockStatePayload = {
  status: string;
  theme: string;
  position: string;
  meetingActive?: boolean;
  hotkeyLabel?: string;
  message?: string;
  idleOpacity?: number;
  hoverButtons?: boolean;
  targetState?: "editable" | "not_editable" | "unknown" | "";
  targetApp?: string;
  livePreview?: string;
};

export const dockAction = (action: string) => invoke("dock_action", { action });

const BAR_WEIGHTS = [0.34, 0.48, 0.63, 0.78, 0.92, 1.0, 0.92, 0.78, 0.63, 0.48, 0.34];
const SPOKES = [0, 1, 2, 3, 4, 5, 6, 7];

function MicGlyph() {
  return (
    <svg viewBox="0 0 18 18" className="pill-mic-svg" aria-hidden="true">
      <rect x="6.4" y="2" width="5.2" height="9" rx="2.6" fill="currentColor" />
      <path
        d="M4 8.5a5 5 0 0 0 10 0M9 13.6v2.6"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.45"
        strokeLinecap="round"
      />
    </svg>
  );
}

function RecordGlyph({ live }: { live: boolean }) {
  return (
    <svg viewBox="0 0 18 18" className="pill-rec-svg" aria-hidden="true">
      <circle
        cx="9"
        cy="9"
        r="6"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
      />
      <circle
        cx="9"
        cy="9"
        r="3"
        fill={live ? "var(--pill-record)" : "currentColor"}
      />
    </svg>
  );
}

export function Dock() {
  const [state, setState] = useState<DockStatePayload>({
    status: "idle",
    theme: "Midnight",
    position: "bottom",
    meetingActive: false,
    hotkeyLabel: "Ctrl + Win",
    message: "",
    idleOpacity: 100,
    hoverButtons: true,
    targetState: "",
    targetApp: "",
    livePreview: "",
  });
  const [liveCaption, setLiveCaption] = useState("");
  const [hovered, setHovered] = useState(false);
  const [hoverPart, setHoverPart] = useState<"mic" | "rec">("mic");
  const [bars, setBars] = useState<number[]>(() => BAR_WEIGHTS.map(() => 0));

  const levelTargetRef = useRef(0);
  const levelRef = useRef(0);
  const phaseRef = useRef(0);
  const barsRef = useRef<number[]>(BAR_WEIGHTS.map(() => 0));
  const hoverTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const dragRef = useRef<{
    startX: number;
    startY: number;
    lastX: number;
    lastY: number;
    dragging: boolean;
    part: "mic" | "rec" | "pill";
  } | null>(null);

  const vertical = state.position === "right";
  const status = state.status || "idle";
  const isIdle = status === "idle";
  const isListening = status === "recording";
  const isBusy = status === "busy";
  const isCopyPrompt = status === "copy_prompt";
  const isText =
    status === "done" ||
    status === "error" ||
    status === "slow" ||
    status === "review" ||
    status === "setup" ||
    status === "loading";

  useEffect(() => {
    document.documentElement.classList.add("floating");
    const subs = [
      listen<DockStatePayload>("dock-state", (e) => {
        if (e.payload && typeof e.payload === "object") {
          setState((prev) => ({ ...prev, ...e.payload }));
        }
      }),
      listen<string>("dock-status", (e) => {
        setState((prev) => ({ ...prev, status: e.payload }));
      }),
      listen<number>("level", (e) => {
        const v = Math.max(0, Math.min(1, Number(e.payload) || 0));
        levelTargetRef.current = Math.max(levelTargetRef.current * 0.4, v);
      }),
      listen<{ text?: string }>("live-transcript", (e) => {
        const txt = (e.payload?.text || "").trim();
        if (txt) setLiveCaption(txt);
      }),
    ];
    Promise.all(subs).then(() => dockAction("ready"));
    return () => {
      subs.forEach((p) => p.then((off) => off()));
    };
  }, []);

  useEffect(() => {
    if (!isListening && !isBusy) {
      setLiveCaption("");
    }
  }, [isListening, isBusy]);

  const idleOpacity = Math.max(0, Math.min(100, state.idleOpacity ?? 100));
  const hoverButtons = state.hoverButtons ?? true;

  // Collapse hover immediately whenever leaving idle state or when hover buttons are disabled.
  useEffect(() => {
    if ((!isIdle || !hoverButtons) && hovered) {
      if (hoverTimerRef.current) clearTimeout(hoverTimerRef.current);
      setHovered(false);
      invoke("dock_hover", { hovered: false }).catch(() => {});
    }
  }, [isIdle, hoverButtons, hovered]);

  // Smooth 60 fps audio envelope for the 11 voice bars (matches FlowPillWidget._on_anim_tick).
  useEffect(() => {
    if (!isListening && !isBusy) {
      barsRef.current = BAR_WEIGHTS.map(() => 0);
      setBars(barsRef.current);
      return;
    }
    let raf = 0;
    let timer: ReturnType<typeof setInterval> | null = null;
    const step = () => {
      phaseRef.current += 0.16;
      const targetLvl = levelTargetRef.current;
      levelRef.current +=
        (targetLvl - levelRef.current) * (targetLvl > levelRef.current ? 0.55 : 0.2);
      levelTargetRef.current *= 0.86;

      const next = BAR_WEIGHTS.map((w, i) => {
        const jitter =
          0.84 + 0.16 * Math.sin(phaseRef.current * (1.3 + 0.17 * i) + i * 1.7);
        const live = Math.min(1.0, levelRef.current * 2.1) * w * jitter;
        const frozen = 0.18 + 0.42 * w;
        const goal = isBusy ? frozen : live;
        const prev = barsRef.current[i] || 0;
        const k = goal > prev ? 0.55 : 0.24;
        return prev + (goal - prev) * k;
      });
      barsRef.current = next;
      setBars(next);
      if (typeof requestAnimationFrame === "function") {
        raf = requestAnimationFrame(step);
      }
    };
    if (typeof requestAnimationFrame === "function") {
      raf = requestAnimationFrame(step);
    } else {
      timer = setInterval(step, 32);
    }
    return () => {
      if (raf && typeof cancelAnimationFrame === "function") {
        cancelAnimationFrame(raf);
      }
      if (timer) clearInterval(timer);
    };
  }, [isListening, isBusy]);

  // macOS gives no hover events to a window that never takes the focus, so the app reports the cursor itself.
  const hoverRef = useRef<(part: string) => void>(() => {});
  useEffect(() => {
    const sub = listen<string>("dock-hover", (e) => hoverRef.current(e.payload));
    return () => {
      sub.then((off) => off());
    };
  }, []);
  hoverRef.current = (part) => {
    if (part === "mic" || part === "rec") setHoverPart(part);
    scheduleHover(!!part);
  };

  const scheduleHover = (next: boolean) => {
    if (!isIdle || !hoverButtons || dragRef.current?.dragging) return;
    if (hoverTimerRef.current) clearTimeout(hoverTimerRef.current);
    hoverTimerRef.current = setTimeout(
      () => {
        setHovered(next);
        invoke("dock_hover", { hovered: next }).catch(() => {});
      },
      next ? 55 : 150,
    );
  };

  const onPointerDown = (
    e: React.PointerEvent,
    part: "mic" | "rec" | "pill",
  ) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    dragRef.current = {
      startX: e.screenX,
      startY: e.screenY,
      lastX: e.screenX,
      lastY: e.screenY,
      dragging: false,
      part,
    };
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const d = dragRef.current;
    if (!d) return;
    const dist =
      Math.abs(e.screenX - d.startX) + Math.abs(e.screenY - d.startY);
    if (!d.dragging && dist >= 6) {
      d.dragging = true;
    }
    if (d.dragging) {
      const dx = e.screenX - d.lastX;
      const dy = e.screenY - d.lastY;
      d.lastX = e.screenX;
      d.lastY = e.screenY;
      if (dx !== 0 || dy !== 0) {
        invoke("dock_drag", { dx, dy, dragging: true }).catch(() => {});
      }
    }
  };

  const onPointerUp = (e: React.PointerEvent) => {
    const d = dragRef.current;
    if (!d) return;
    dragRef.current = null;
    if (d.dragging) {
      invoke("dock_drag", { dx: 0, dy: 0, dragging: false }).catch(() => {});
      return;
    }
    e.stopPropagation();
    if (d.part === "rec") {
      dockAction("meeting");
    } else if (isCopyPrompt) {
      dockAction("copy_last");
    } else if (status === "review" || status === "error" || status === "setup" || status === "loading") {
      dockAction("open");
    } else if (isListening && state.meetingActive) {
      dockAction("meeting");
    } else {
      dockAction("dictate");
    }
  };

  const onContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    invoke("dock_menu").catch(() => dockAction("move"));
  };

  const statusMessage =
    state.message ||
    (status === "done"
      ? "Done"
      : status === "copy_prompt"
        ? "Not pasted — copy?"
        : status === "review"
          ? "Review clip"
          : status === "setup"
            ? "Set up model"
            : status === "loading"
              ? "Warming GPU…"
              : status === "error"
                ? "Something went wrong"
                : "");

  const tipPlain =
    hoverPart === "rec"
      ? state.meetingActive
        ? "Stop recording"
        : "Record"
      : "Dictate";
  const tipBold = hoverPart === "rec" ? "" : state.hotkeyLabel || "";

  const showHover = isIdle && hoverButtons && hovered;
  const idleGhost = isIdle && idleOpacity === 0 && !hoverButtons;
  const dictationActive = (isListening || isBusy) && !state.meetingActive;
  const targetNotEditable = dictationActive && state.targetState === "not_editable";
  const targetReady = dictationActive && !targetNotEditable;
  const previewText = (state.livePreview || liveCaption || "").trim();
  const shortPreview =
    previewText.length > 42 ? `…${previewText.slice(-41).trimStart()}` : previewText;

  const liveBadgeText = targetNotEditable
    ? "No text field · will copy"
    : shortPreview
      ? shortPreview
      : isListening && state.targetApp
        ? `Typing in ${state.targetApp}`
        : isListening && state.targetState === "editable"
          ? "Typing at cursor"
          : "";

  return (
    <div
      className={`pill-stage pill-${state.theme} ${vertical ? "vertical" : "horizontal"}`}
      onContextMenu={onContextMenu}
    >
      <div
        className="pill-anchor"
        onMouseEnter={() => scheduleHover(true)}
        onMouseLeave={() => scheduleHover(false)}
      >
        {/* Live target-field confidence & streaming phrase badge above/beside the active capsule */}
        {dictationActive && liveBadgeText && (
          <div
            className={`pill-live-badge ${targetNotEditable ? "warn" : "ready"}`}
            role="status"
          >
            <span className="pill-live-dot" aria-hidden="true" />
            <span className="pill-live-text" dir="auto">
              {liveBadgeText}
            </span>
          </div>
        )}

        {/* Tooltip pill shown above (bottom dock) or left (right dock) on hover */}
        {showHover && (
          <div
            className={`pill-tip ${hoverPart === "rec" ? "on-rec" : "on-mic"}`}
            role="tooltip"
          >
            <span className="tip-quiet">{tipPlain}</span>
            {tipBold && <strong className="tip-bold">{tipBold}</strong>}
          </div>
        )}

        {/* Hover expanded controls: Mic capsule + Record circle */}
        {hoverButtons && (
          <div className={`pill-hover-group ${showHover ? "show" : ""}`}>
            <button
              type="button"
              className="pill-shell pill-mic-btn"
              aria-label={tipBold ? `Dictate (${tipBold})` : "Dictate"}
              onMouseEnter={() => setHoverPart("mic")}
              onPointerDown={(e) => onPointerDown(e, "mic")}
              onPointerMove={onPointerMove}
              onPointerUp={onPointerUp}
            >
              <MicGlyph />
            </button>
            <button
              type="button"
              className={`pill-shell pill-rec-btn ${state.meetingActive ? "live" : ""}`}
              aria-label={state.meetingActive ? "Stop recording" : "Record meeting"}
              onMouseEnter={() => setHoverPart("rec")}
              onPointerDown={(e) => onPointerDown(e, "rec")}
              onPointerMove={onPointerMove}
              onPointerUp={onPointerUp}
            >
              <RecordGlyph live={!!state.meetingActive} />
            </button>
          </div>
        )}

        {/* Main morphing capsule: tiny idle outline -> active voice bars -> processing spinner -> status text */}
        <div
          className={`pill-hit-pad ${showHover ? "hidden" : ""} ${idleGhost ? "ghost" : ""}`}
          onPointerDown={(e) => onPointerDown(e, "pill")}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
        >
          <div
            className={`pill-shell pill-capsule state-${status} ${isText ? "text-mode" : ""} ${isCopyPrompt ? "prompt-mode" : ""} ${targetReady ? "target-ready" : ""} ${targetNotEditable ? "target-none" : ""}`}
            style={isIdle ? { opacity: idleOpacity / 100 } : undefined}
            role={isCopyPrompt ? "status" : "button"}
            aria-label={
              isListening
                ? "Stop recording"
                : isBusy
                  ? "Processing speech"
                  : isCopyPrompt || isText
                    ? statusMessage
                    : "WhisperLM floating dock"
            }
          >
            {(isListening || isBusy) && (
              <div className={`pill-bars ${isBusy ? "busy" : ""}`} aria-hidden="true">
                {bars.map((val, idx) => {
                  const len = Math.max(2.4, Math.min(15, val * 15));
                  const voiced = Math.min(1, Math.max(0, (len - 2.9) / 3));
                  const opacity = (0.42 + 0.58 * voiced) * (isBusy ? 0.5 : 1);
                  return (
                    <i
                      key={idx}
                      style={
                        vertical
                          ? { width: `${len.toFixed(1)}px`, opacity }
                          : { height: `${len.toFixed(1)}px`, opacity }
                      }
                    />
                  );
                })}
              </div>
            )}

            {isBusy && (
              <svg
                viewBox="0 0 16 16"
                className="pill-spinner"
                aria-hidden="true"
              >
                {SPOKES.map((k) => {
                  const angle = k * 45;
                  return (
                    <line
                      key={k}
                      x1="8"
                      y1="2.8"
                      x2="8"
                      y2="5.4"
                      stroke="currentColor"
                      strokeWidth="1.6"
                      strokeLinecap="round"
                      opacity={0.18 + (k / 7) * 0.72}
                      transform={`rotate(${angle} 8 8)`}
                    />
                  );
                })}
              </svg>
            )}

            {isText && (
              <span className={`pill-text ${status === "error" ? "err" : ""}`}>
                {statusMessage}
              </span>
            )}

            {isCopyPrompt && (
              <div className="pill-prompt">
                <span className="pill-text">{statusMessage}</span>
                <button
                  type="button"
                  className="pill-copy-btn"
                  onPointerDown={(e) => e.stopPropagation()}
                  onPointerUp={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    dockAction("copy_last");
                  }}
                >
                  Copy
                </button>
                <button
                  type="button"
                  className="pill-dismiss-btn"
                  aria-label="Dismiss"
                  onPointerDown={(e) => e.stopPropagation()}
                  onPointerUp={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    dockAction("dismiss_copy");
                  }}
                >
                  ×
                </button>
              </div>
            )}
          </div>

          {/* Red indicator dot next to idle capsule while a meeting recording is running */}
          {isIdle && state.meetingActive && (
            <span className="pill-rec-dot" aria-hidden="true" />
          )}
        </div>
      </div>
    </div>
  );
}
