export type CustomApiFormat = "openai" | "gemini" | "deepgram";

export type CustomApiConfig = {
  label: string;
  format: CustomApiFormat;
  endpoint: string;
  model: string;
  headerName: string;
};

export type CleanupProvider = "off" | "qwen" | "gemini" | "openai" | "groq" | "custom";

export type CleanupConfig = {
  provider: CleanupProvider;
  endpoint: string;
  model: string;
  format: "openai" | "gemini";
};

export const DEFAULT_CUSTOM_API: CustomApiConfig = {
  label: "Custom API",
  format: "openai",
  endpoint: "",
  model: "",
  headerName: "",
};

export const DEFAULT_CLEANUP_CONFIG: CleanupConfig = {
  provider: "off",
  endpoint: "",
  model: "",
  format: "openai",
};

export type HostedOption = {
  id: "gemini" | "openai" | "groq" | "groq-large";
  provider: "Google Gemini" | "OpenAI" | "Groq";
  title: string;
  apiModel: string;
  note: string;
  maxSeconds: number;
  keyLabel: string;
};

export const HOSTED_MODELS: HostedOption[] = [
  {
    id: "gemini",
    provider: "Google Gemini",
    title: "Google Gemini · Gemini 3.8 Flash",
    apiModel: "gemini-3.8-flash",
    note: "Multimodal speech transcription with strong English & Arabic accuracy. Inline audio up to ~7 min.",
    maxSeconds: 430,
    keyLabel: "Google Gemini API key",
  },
  {
    id: "openai",
    provider: "OpenAI",
    title: "OpenAI · GPT Transcribe",
    apiModel: "gpt-transcribe",
    note: "OpenAI's recommended speech-to-text transcription model. Clips up to 24 MB (~12.5 min).",
    maxSeconds: 749,
    keyLabel: "OpenAI API key",
  },
  {
    id: "groq",
    provider: "Groq",
    title: "Groq · Whisper Large v3 Turbo",
    apiModel: "whisper-large-v3-turbo",
    note: "Ultra-fast hosted Whisper Large v3 Turbo. Clips up to 24 MB (~12.5 min).",
    maxSeconds: 749,
    keyLabel: "Groq API key",
  },
  {
    id: "groq-large",
    provider: "Groq",
    title: "Groq · Whisper Large v3",
    apiModel: "whisper-large-v3",
    note: "Full Whisper Large v3 on Groq for maximum multilingual accuracy. Clips up to 24 MB.",
    maxSeconds: 749,
    keyLabel: "Groq API key",
  },
];

export const CUSTOM_API_PRESETS: Array<{
  name: string;
  format: CustomApiFormat;
  endpoint: string;
  model: string;
  headerName?: string;
}> = [
  {
    name: "Fireworks Whisper",
    format: "openai",
    endpoint: "https://audio-turbo.us-virginia-1.direct.fireworks.ai/v1/audio/transcriptions",
    model: "whisper-v3-turbo",
  },
  {
    name: "Deepgram Nova-3",
    format: "deepgram",
    endpoint: "https://api.deepgram.com/v1/listen",
    model: "nova-3",
  },
  {
    name: "Gemini Custom Model",
    format: "gemini",
    endpoint: "https://generativelanguage.googleapis.com",
    model: "gemini-3.8-flash",
  },
  {
    name: "Local Whisper Server",
    format: "openai",
    endpoint: "http://127.0.0.1:8178/inference",
    model: "whisper-1",
  },
];

const LOCAL_NAMES: Record<string, string> = {
  tiny: "Whisper Tiny",
  base: "Whisper Base",
  small: "Whisper Small",
  "large-v3-turbo": "Whisper Large v3 Turbo",
  vulkan: "Whisper Large v3 Turbo · Vulkan GPU",
  "vulkan-large": "Whisper Large v3 · Vulkan GPU",
};

const MODEL_IDS: Record<string, string> = {
  tiny: "ggml-tiny.bin",
  base: "ggml-base.bin",
  small: "ggml-small.bin",
  "large-v3-turbo": "ggml-large-v3-turbo.bin",
  vulkan: "ggml-large-v3-turbo.bin",
  "vulkan-large": "ggml-large-v3.bin",
  gemini: "gemini-3.8-flash",
  openai: "gpt-transcribe",
  groq: "whisper-large-v3-turbo",
  "groq-large": "whisper-large-v3",
};

export function isHostedModel(id: string): boolean {
  return (
    id === "gemini" ||
    id === "openai" ||
    id === "groq" ||
    id === "groq-large" ||
    id === "custom"
  );
}

export function isLocalCustomEndpoint(custom?: CustomApiConfig): boolean {
  const ep = (custom?.endpoint || "").trim().toLowerCase();
  return (
    ep.startsWith("http://127.0.0.1") ||
    ep.startsWith("http://localhost") ||
    ep.startsWith("http://[::1]")
  );
}

export function providerFor(id: string, custom?: CustomApiConfig): string {
  if (id === "gemini") return "Google Gemini";
  if (id === "openai") return "OpenAI";
  if (id === "groq" || id === "groq-large") return "Groq";
  if (id === "custom") return custom?.label?.trim() || "Custom API";
  if (id === "vulkan" || id === "vulkan-large") return "Local Vulkan GPU";
  return "Local CPU";
}

export function keySlotFor(id: string): string {
  if (id === "groq" || id === "groq-large") return "groq";
  if (id === "openai") return "openai";
  if (id === "gemini") return "gemini";
  if (id === "custom") return "custom";
  return "";
}

export function modelName(id: string, custom?: CustomApiConfig): string {
  if (!id) return "Set up model";
  if (LOCAL_NAMES[id]) return LOCAL_NAMES[id];
  const hosted = HOSTED_MODELS.find((m) => m.id === id);
  if (hosted) return hosted.title;
  if (id === "custom") {
    const label = custom?.label?.trim() || "Custom API";
    const model = custom?.model?.trim();
    return model ? `${label} · ${model}` : label;
  }
  return id;
}

export function modelCode(id: string, custom?: CustomApiConfig): string {
  if (id === "custom") return custom?.model?.trim() || custom?.format || "custom";
  return MODEL_IDS[id] || id;
}

export function hostedMaxSeconds(id: string, custom?: CustomApiConfig): number {
  if (id === "gemini" || (id === "custom" && custom?.format === "gemini")) {
    return 430;
  }
  return 749.99;
}

export const HOLD_HOTKEYS_WIN = [
  { id: "ctrl+win", label: "Ctrl + Win (Hold to talk · double-tap locks)" },
  { id: "right_ctrl", label: "Right Ctrl" },
  { id: "ctrl+shift+space", label: "Ctrl + Shift + Space" },
  { id: "f9", label: "F9" },
  { id: "f8", label: "F8" },
  { id: "pause", label: "Pause / Break" },
  { id: "", label: "Off" },
];

/** The same keys. On Linux the Windows key is called Super. */
export const HOLD_HOTKEYS_LINUX = HOLD_HOTKEYS_WIN.map((h) => ({
  ...h,
  label: h.label.replace("Win", "Super"),
}));

export const HOLD_HOTKEYS_MAC = [
  { id: "ctrl+cmd", label: "Control + Command (Hold to talk · double-tap locks)" },
  { id: "fn", label: "Fn (🌐)" },
  { id: "right_alt", label: "Right Option" },
  { id: "right_cmd", label: "Right Command" },
  { id: "cmd+shift+space", label: "Command + Shift + Space" },
  { id: "f9", label: "F9" },
  { id: "f8", label: "F8" },
  { id: "", label: "Off" },
];

export const TOGGLE_HOTKEYS_WIN = [
  { id: "ctrl+shift+j", label: "Ctrl + Shift + J" },
  { id: "ctrl+shift+space", label: "Ctrl + Shift + Space" },
  { id: "ctrl+alt+space", label: "Ctrl + Alt + Space" },
  { id: "f10", label: "F10" },
  { id: "", label: "Off" },
];

export const TOGGLE_HOTKEYS_MAC = [
  { id: "cmd+shift+j", label: "Command + Shift + J" },
  { id: "cmd+alt+space", label: "Command + Option + Space" },
  { id: "f10", label: "F10" },
  { id: "", label: "Off" },
];

export function hotkeyPretty(spec: string, platform?: string): string {
  if (!spec) return "Off";
  const mac = platform === "macos";
  return spec
    .split("+")
    .map((p) => {
      const k = p.trim().toLowerCase();
      if (k === "cmd" || (mac && k === "win")) return "Command";
      if (k === "right_alt") return "Right Option";
      if (k === "right_cmd") return "Right Command";
      if (k === "fn") return "Fn";
      if (k === "win") return platform === "linux" ? "Super" : "Win";
      if (k === "ctrl") return mac ? "Control" : "Ctrl";
      if (k === "right_ctrl") return "Right Ctrl";
      if (k === "alt") return mac ? "Option" : "Alt";
      if (k === "shift") return "Shift";
      if (k === "space") return "Space";
      return k.toUpperCase();
    })
    .join(" + ");
}
