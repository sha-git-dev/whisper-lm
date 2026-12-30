export type Model = {
  id: string;
  name?: string;
  file?: string;
  note?: string;
  bytes: number;
  ram: number;
};

export type CloudDrive = {
  provider: string;
  name: string;
  path: string;
  hasBackup: boolean;
};

export type StartupStatus = {
  supported: boolean;
  installed: boolean;
  enabled: boolean;
  blockedByOs: boolean;
  detail: string;
};

export type UpdateInfo = {
  currentVersion: string;
  version: string;
  tagName: string;
  releaseNotes: string;
  assetName: string;
  downloadUrl: string;
  sizeBytes: number;
  sha256: string;
  htmlUrl: string;
  canAutoInstall: boolean;
};

export type CaretRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type TargetContext = {
  appName: string;
  fieldState: "editable" | "not_editable" | "unknown";
  caretRect?: CaretRect | null;
  hwnd: number;
};

export type Hardware = {
  platform: string;
  arch: string;
  version?: string;
  free: number;
  ram: number;
  cores: number;
  ready: string[];
  engines?: {
    vulkan: boolean;
    vulkanLarge?: boolean;
    vulkanServer?: boolean;
    qwen: boolean;
    ffmpeg?: boolean;
    screenVideo?: boolean;
    metal?: boolean;
    qwenEngine?: boolean;
    /** Only on Linux with Wayland, where the desktop has to run the shortcut. */
    toggleCommand?: string | null;
    gpuName?: string;
  };
  textModel?: Model;
  textReady?: boolean;
  devices?: string[];
  drives?: CloudDrive[];
  legacyAvailable?: boolean;
  startup?: StartupStatus | null;
  models: Model[];
};

export type Permissions = {
  microphone: "granted" | "ask" | "denied";
  accessibility: boolean;
  screen: boolean;
};

export type EngineStatus = {
  gpuName: string;
  whisperState: "ready" | "starting" | "off";
  whisperModel: string;
  llamaState: "ready" | "starting" | "off";
};

export type CaptureTarget = {
  id: string;
  kind: "all_screens" | "screen" | "window";
  label: string;
  subtitle: string;
  x: number;
  y: number;
  width: number;
  height: number;
  windowTitle?: string | null;
  preview?: string | null;
};

export type Note = {
  id: string;
  date: number;
  text: string;
  seconds: number;
  meeting: boolean;
  raw?: string;
  summary?: string;
  video?: boolean;
  app?: string;
  model: string;
  modelLabel?: string;
};

export type StagedInfo = {
  seconds: number;
  hasVideo: boolean;
  preTranscribed?: string;
  alreadyTyped?: string;
};

export const mb = (bytes: number) => Math.ceil(bytes / 1e6) + " MB";
export const gb = (bytes: number) => (bytes / 2 ** 30).toFixed(1) + " GiB";

export const clock = (n: number) => {
  const total = Math.max(0, Math.floor(n || 0));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${m}:${String(s).padStart(2, "0")}`;
};

/** The biggest model takes a long time on a processor. */
export const slowHere = (m: { id: string }, hw: Hardware) =>
  m.id === "large-v3-turbo" && !hw.engines?.vulkanServer && !hw.engines?.metal;

export function recommend(hw: Hardware) {
  const ram = hw.ram / 2 ** 30;
  const allowed = hw.models.filter(
    (m) => hw.ready.includes(m.id) || m.bytes + 1e8 <= hw.free,
  );
  return allowed
    .filter(
      (m) =>
        ram >= m.ram * 0.95 &&
        (m.id === "tiny" || hw.cores >= 4) &&
        (m.id !== "large-v3-turbo" || !!hw.engines?.metal),
    )
    .at(-1)?.id;
}

export function suggestions(notes: Note[], words: string[], ignored: string[]) {
  const excluded = new Set([...words, ...ignored].map((x) => x.toLowerCase()));
  const count = new Map<string, number>();
  for (const note of notes.slice(0, 40)) {
    const terms = note.text.match(/[\p{L}][\p{L}\p{N}-]{3,39}/gu) || [];
    for (const term of new Set(terms)) {
      if (
        !excluded.has(term.toLowerCase()) &&
        /[\p{Lu}\d-]/u.test(term.slice(1))
      ) {
        count.set(term, (count.get(term) || 0) + 1);
      }
    }
  }
  return [...count]
    .filter(([, n]) => n >= 2)
    .sort((a, b) => b[1] - a[1])
    .map(([word]) => word);
}

/** Gives up on a promise after a while, so nothing can hang without a word. */
export function within<T>(job: Promise<T>, seconds: number, reason: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout>;
  return Promise.race([
    job,
    new Promise<T>((_, reject) => {
      timer = setTimeout(() => reject(new Error(reason)), seconds * 1000);
    }),
  ]).finally(() => clearTimeout(timer));
}

let sharedAudioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  try {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext })
        .webkitAudioContext;
    if (!AudioCtx) return null;
    if (!sharedAudioCtx || sharedAudioCtx.state === "closed") {
      sharedAudioCtx = new AudioCtx();
    }
    if (sharedAudioCtx.state === "suspended") {
      sharedAudioCtx.resume().catch(() => {});
    }
    return sharedAudioCtx;
  } catch {
    return null;
  }
}

export function warmChime() {
  getAudioContext();
}

export function playChime(kind: "start" | "stop" | "error") {
  try {
    const ctx = getAudioContext();
    if (!ctx) return;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    const now = ctx.currentTime;
    if (kind === "start") {
      osc.frequency.setValueAtTime(520, now);
      osc.frequency.exponentialRampToValueAtTime(740, now + 0.068);
    } else if (kind === "error") {
      osc.frequency.setValueAtTime(330, now);
      osc.frequency.exponentialRampToValueAtTime(220, now + 0.085);
    } else {
      osc.frequency.setValueAtTime(660, now);
      osc.frequency.exponentialRampToValueAtTime(440, now + 0.085);
    }
    gain.gain.setValueAtTime(0.001, now);
    gain.gain.exponentialRampToValueAtTime(0.06, now + 0.012);
    gain.gain.exponentialRampToValueAtTime(0.001, now + 0.1);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.11);
  } catch {
    // Ignore in environments without Web Audio (e.g. JSDOM tests).
  }
}
