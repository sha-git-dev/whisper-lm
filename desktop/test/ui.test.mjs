import { build } from "esbuild";
import { JSDOM } from "jsdom";
import { test } from "node:test";
import assert from "node:assert/strict";
import { setTimeout as wait } from "node:timers/promises";

const result = await build({
  entryPoints: ["src/main.tsx"],
  bundle: true,
  write: false,
  format: "iife",
  loader: { ".css": "empty", ".ttf": "empty" },
  define: { "process.env.NODE_ENV": '"production"' },
  plugins: [
    {
      name: "test-bridge",
      setup(builder) {
        builder.onResolve({ filter: /^@tauri-apps/ }, (args) => ({
          path: args.path,
          namespace: "mock",
        }));
        builder.onLoad({ filter: /.*/, namespace: "mock" }, () => ({
          contents: `
            export const invoke = (...args) => window.command(...args);
            export const listen = async (event, cb) => {
              window.__listeners = window.__listeners || {};
              window.__listeners[event] = window.__listeners[event] || [];
              window.__listeners[event].push(cb);
              return () => {
                window.__listeners[event] = (window.__listeners[event] || []).filter(fn => fn !== cb);
              };
            };
          `,
        }));
      },
    },
  ],
});

const ui = result.outputFiles[0].text;

async function setup(t, opts = {}) {
  const url = opts.dock ? "http://localhost/?view=dock" : "http://localhost/";
  const dom = new JSDOM('<div id="root"></div>', {
    url,
    runScripts: "outside-only",
  });
  const { window: w } = dom;
  t.after(() => w.close());

  w.URL.createObjectURL = () => "blob:mock-media";
  w.URL.revokeObjectURL = () => {};
  if (opts.storage) {
    for (const [k, v] of Object.entries(opts.storage)) {
      w.localStorage.setItem(k, JSON.stringify(v));
    }
  }

  const calls = [];
  const hw = opts.hw || {
    platform: "windows",
    arch: "x86_64",
    free: 300e6,
    ram: 4 * 2 ** 30,
    cores: 2,
    ready: [],
    engines: { vulkan: false, vulkanLarge: false, qwen: false, ffmpeg: true },
    devices: ["USB Studio Mic"],
    drives: [],
    legacyAvailable: false,
    models: [
      {
        id: "tiny",
        name: "Whisper Tiny",
        file: "ggml-tiny.bin",
        note: "Fastest",
        ram: 4,
        bytes: 77691713,
      },
      {
        id: "small",
        name: "Whisper Small",
        file: "ggml-small.bin",
        note: "Stronger",
        ram: 8,
        bytes: 487601967,
      },
    ],
  };

  w.command = async (name, args) => {
    calls.push([name, args]);
    if (name === "hardware") return hw;
    if (name === "permissions") return opts.permissions || null;
    if (name === "download") hw.ready.push(args.id);
    if (name === "import_wav" || name === "finish") {
      if (opts.finish) return opts.finish();
      return { seconds: 9, hasVideo: !!opts.hasVideo };
    }
    if (name === "inspect_target") {
      return opts.inspectTarget
        ? opts.inspectTarget()
        : { appName: "Chrome", fieldState: "editable", caretRect: { x: 400, y: 260, width: 2, height: 22 }, hwnd: 101 };
    }
    if (name === "check_for_update") {
      return opts.updateInfo !== undefined ? opts.updateInfo : null;
    }
    if (name === "install_update") {
      return opts.installUpdate ? opts.installUpdate(args) : "relaunching";
    }
    if (name === "set_startup_enabled") {
      const next = {
        supported: true,
        installed: true,
        enabled: !!args.enabled,
        blockedByOs: false,
        detail: args.enabled
          ? "Starts silently in the background when you sign in to Windows."
          : "Not set to launch at sign-in yet.",
      };
      hw.startup = next;
      return next;
    }
    if (name === "save_recording") return !!opts.hasVideo;
    if (name === "playback" || name === "playback_video") {
      return new Uint8Array([1, 2, 3, 4]).buffer;
    }
    if (name === "waveform") return [0.2, 0.8, 0.5, 0.9, 0.3];
    if (name === "list_capture_targets") {
      return [
        {
          id: "all_screens",
          kind: "all_screens",
          label: "All Screens",
          subtitle: "2 displays · 3840×1080",
          x: 0,
          y: 0,
          width: 3840,
          height: 1080,
          preview: "data:image/bmp;base64,Qk0=",
        },
        {
          id: "screen-1",
          kind: "screen",
          label: "Screen 1 (Main)",
          subtitle: "1920×1080",
          x: 0,
          y: 0,
          width: 1920,
          height: 1080,
          preview: "data:image/bmp;base64,Qk0=",
        },
        {
          id: "win-101",
          kind: "window",
          label: "VS Code — WhisperLM",
          subtitle: "1280×800",
          x: 100,
          y: 100,
          width: 1280,
          height: 800,
          windowTitle: "WhisperLM - Visual Studio Code",
          preview: "data:image/bmp;base64,Qk0=",
        },
      ];
    }
    if (name === "transcribe") {
      if (opts.transcribe) return opts.transcribe();
      return opts.transcript || "Hello WhisperLM world";
    }
    if (name === "edit_text") {
      return args.summary
        ? "Overview\nTeam aligned on Rust release."
        : "Hello, WhisperLM world.";
    }
    if (name === "paste_text") {
      return opts.pasteText ? opts.pasteText(args) : { status: "pasted" };
    }
  };

  const emit = async (event, payload) => {
    const fns = w.__listeners?.[event] || [];
    for (const fn of fns) fn({ payload });
    await wait(65);
  };

  w.eval(ui);

  const find = (s) =>
    [...w.document.querySelectorAll("button,summary")].find(
      (el) => el.textContent.trim() === s,
    );
  const click = async (s) => {
    const el = find(s);
    assert.ok(el, "Missing control: " + s);
    assert.ok(!el.disabled, "Control disabled: " + s);
    el.click();
    await wait(45);
  };
  const input = async (selector, value) => {
    const el = w.document.querySelector(selector);
    assert.ok(el, "Missing input: " + selector);
    const proto =
      el.tagName === "SELECT"
        ? w.HTMLSelectElement.prototype
        : w.HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value").set.call(el, value);
    el.dispatchEvent(new w.Event("input", { bubbles: true }));
    el.dispatchEvent(new w.Event("change", { bubbles: true }));
    await wait(25);
  };

  if (!opts.dock) {
    for (let i = 0; i < 30 && !find("Download"); i++) await wait(20);
  } else {
    for (
      let i = 0;
      i < 30 && !w.document.documentElement.classList.contains("floating");
      i++
    ) {
      await wait(20);
    }
    await wait(20);
  }
  return { w, calls, find, click, input, emit };
}

test("small hardware recommendation, explicit model labels, local dictation and collapsed coffee", async (t) => {
  const { w, calls, click } = await setup(t);
  assert.match(
    w.document.querySelector(".choice").textContent,
    /Whisper Tiny.*ggml-tiny\.bin.*Recommended/,
  );
  // Small model doesn't fit in 300 MB free space, so Download button is disabled.
  const choiceBtns = [...w.document.querySelectorAll(".choice button")];
  assert.ok(choiceBtns[1].disabled);

  // Floating dock initializes on bottom edge automatically.
  assert.ok(
    calls.some(
      ([name, args]) => name === "configure_dock" && args.position === "bottom",
    ),
  );

  await click("Download");
  await click("Go to Home");
  // Header pill shows explicit human-readable model name.
  assert.match(
    w.document.querySelector(".pill").textContent,
    /Whisper Tiny/,
  );

  await click("Start dictation");
  await click("Stop");
  assert.match(w.document.body.textContent, /Hello WhisperLM world/);
  // Home stats strip shows total word count (3 words), 1 dictation, 1 day, and 30-day chart.
  assert.match(w.document.querySelector(".midnight-strip").textContent, /3\s*words.*1\s*dictation.*1\s*day/s);
  assert.equal(w.document.querySelectorAll(".days-slot").length, 30);
  assert.match(w.document.querySelector(".bucket-heading").textContent, /Today/);
  // Clicking a dictation row copies it immediately.
  w.document.querySelector(".home-row").click();
  await wait(25);
  assert.ok(calls.some(([name, args]) => name === "copy_text" && args.text === "Hello WhisperLM world"));
  assert.equal(
    calls.find(([name]) => name === "transcribe")[1].allowUpload,
    false,
  );

  await click("About");
  const details = w.document.querySelector("details");
  assert.equal(details.open, false);
  await click("Buy me a coffee");
  await click("Ethereum");
  assert.equal(details.open, true);
  assert.match(details.querySelector("code").textContent, /^0x/);
  // Personal name must not appear anywhere in About.
  assert.doesNotMatch(w.document.body.textContent, /\bBLOS\b/i);
});

test("cloud providers (Gemini, OpenAI, Groq) & Custom API require approval and never persist keys", async (t) => {
  const { w, calls, click, input } = await setup(t);

  // Built-in Google Gemini option
  await click("Use Gemini");
  await input("[type=password]", "gemini-secret-123");
  await click("Go to Home");
  await click("Import WAV");
  assert.ok(!calls.some(([name]) => name === "transcribe"));
  await click("Discard");
  await click("Import WAV");
  await click("Send to Google Gemini");
  const geminiCall = calls.find(([name]) => name === "transcribe");
  assert.equal(geminiCall[1].model, "gemini");
  assert.equal(geminiCall[1].allowUpload, true);
  assert.equal(geminiCall[1].apiKey, "gemini-secret-123");
  assert.ok(!JSON.stringify(w.localStorage).includes("gemini-secret-123"));

  // Custom API (bring your own API)
  await click("Settings");
  await click("Use Custom API");
  await click("Fireworks Whisper");
  await input("#custom-key", "custom-api-secret-999");
  await click("Go to Home");
  assert.match(
    w.document.querySelector(".pill").textContent,
    /Fireworks Whisper · whisper-v3-turbo/,
  );
  await click("Import WAV");
  await click("Send to Fireworks Whisper");
  const customCall = calls.filter(([name]) => name === "transcribe").at(-1);
  assert.equal(customCall[1].model, "custom");
  assert.equal(customCall[1].customApi.format, "openai");
  assert.equal(customCall[1].customApi.model, "whisper-v3-turbo");
  assert.match(customCall[1].customApi.endpoint, /^https:\/\/audio-turbo/);
  assert.ok(!JSON.stringify(w.localStorage).includes("custom-api-secret-999"));
});

test("floating FlowPill dock morphs idle -> hover tooltip -> 11 voice bars -> busy spinner and context menu", async (t) => {
  const { w, calls, emit } = await setup(t, { dock: true });
  assert.ok(w.document.documentElement.classList.contains("floating"));
  assert.ok(
    calls.some(([name, args]) => name === "dock_action" && args.action === "ready"),
  );

  // Idle starts as the tiny outlined capsule (not hovered)
  const stage = w.document.querySelector(".pill-stage");
  assert.ok(w.document.querySelector(".pill-capsule.state-idle"));
  assert.ok(!w.document.querySelector(".pill-hover-group.show"));

  // Hover reveals Mic + Record controls + "Dictate Ctrl + Win" tooltip
  const anchor = w.document.querySelector(".pill-anchor");
  anchor.dispatchEvent(new w.MouseEvent("mouseover", { bubbles: true }));
  await wait(80);
  assert.ok(w.document.querySelector(".pill-hover-group.show"));
  assert.match(w.document.querySelector(".pill-tip").textContent, /Dictate.*Ctrl \+ Win/);

  // Listening state morphs into 11 voice bars + theme + right-edge orientation
  await emit("dock-state", {
    status: "recording",
    theme: "Comic",
    position: "right",
    meetingActive: false,
    hotkeyLabel: "Ctrl + Win",
  });
  assert.ok(stage.classList.contains("pill-Comic"));
  assert.ok(stage.classList.contains("vertical"));
  assert.equal(w.document.querySelectorAll(".pill-bars i").length, 11);

  // Busy state adds 8-spoke spinner
  await emit("dock-state", {
    status: "busy",
    theme: "Comic",
    position: "right",
    meetingActive: false,
    hotkeyLabel: "Ctrl + Win",
  });
  assert.ok(w.document.querySelector(".pill-spinner"));
  assert.equal(w.document.querySelectorAll(".pill-spinner line").length, 8);

  // Right-click opens native context menu
  stage.dispatchEvent(new w.MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  await wait(20);
  assert.ok(calls.some(([name]) => name === "dock_menu"));
});

test("meetings inline video player, waveform, summaries, dictionary Yes/No and theme switching", async (t) => {
  const { w, calls, click } = await setup(t, {
    hasVideo: true,
    transcript: "Project WhisperLM and Qwen3 discussed. WhisperLM rocks.",
    hw: {
      platform: "windows",
      arch: "x86_64",
      free: 5e9,
      ram: 16 * 2 ** 30,
      cores: 8,
      ready: ["tiny"],
      engines: { vulkan: true, vulkanLarge: true, qwen: true, ffmpeg: true },
      devices: ["Studio Mic"],
      drives: [],
      legacyAvailable: false,
      models: [
        {
          id: "tiny",
          name: "Whisper Tiny",
          file: "ggml-tiny.bin",
          ram: 4,
          bytes: 77691713,
        },
      ],
    },
  });

  // Switch theme to Comic and verify root class updates.
  await click("ComicSunny ink sheet with colorful folder tabs.");
  assert.ok(w.document.querySelector(".app.Comic"));

  // Local Vulkan GPU model auto-selects when installed on Windows.
  assert.match(w.document.querySelector(".choice").textContent, /Whisper Large v3 Turbo · Vulkan GPU/);
  assert.match(w.document.querySelector(".choice button").textContent, /Active/);

  // Record a meeting with screen/app preview picker + video + summarize using Qwen.
  await click("Meetings");
  const screenBox = [...w.document.querySelectorAll("input[type=checkbox]")].at(-1);
  screenBox.click();
  await wait(60);
  assert.ok(w.document.querySelector(".capture-picker"), "Capture picker should appear");
  assert.equal(w.document.querySelectorAll(".capture-card").length, 3);
  assert.ok(w.document.querySelector(".capture-card img"), "Thumbnails should render");
  await click("Active apps");
  assert.equal(w.document.querySelectorAll(".capture-card").length, 1);
  assert.match(w.document.querySelector(".capture-card").textContent, /VS Code/);
  w.document.querySelector(".capture-card").click();
  await wait(25);
  await click("Record meeting");
  const startCall = calls.filter(([name]) => name === "start").at(-1);
  assert.equal(startCall[1].screenTarget.id, "win-101");
  await click("Stop recording");
  await wait(50);

  assert.ok(w.document.querySelector("video"), "Inline video player should render");
  assert.ok(
    w.document.querySelector(".waveform-box"),
    "Interactive waveform should render",
  );
  await click("Summarize");
  await wait(40);
  assert.match(
    w.document.body.textContent,
    /Team aligned on Rust release/,
  );

  // Dictionary shows repeated term suggestion at top with Yes/No controls,
  // and Comic Home shows the starburst word count badge.
  await click("Home");
  await click("Start dictation");
  await click("Stop");
  assert.ok(w.document.querySelector(".comic-burst"), "Comic Home should show starburst word count");
  assert.match(w.document.querySelector(".comic-burst").textContent, /words!/);
  await click("Dictionary");
  assert.match(w.document.querySelector(".suggest-card").textContent, /WhisperLM/);
  await click("Yes");
  assert.match(w.document.querySelector(".term").textContent, /WhisperLM/);
});

test("auto-upgrades legacy CPU small selection to Vulkan GPU and warms servers", async (t) => {
  const { w, calls } = await setup(t, {
    storage: { model: "small" },
    hw: {
      platform: "windows",
      arch: "x86_64",
      free: 5e9,
      ram: 16 * 2 ** 30,
      cores: 8,
      ready: ["small"],
      engines: {
        vulkan: true,
        vulkanLarge: true,
        vulkanServer: true,
        qwen: true,
        ffmpeg: true,
        gpuName: "AMD Radeon RX 9070 XT",
      },
      devices: ["Studio Mic"],
      drives: [],
      legacyAvailable: false,
      models: [
        {
          id: "small",
          name: "Whisper Small",
          file: "ggml-small.bin",
          ram: 8,
          bytes: 487601967,
        },
      ],
    },
  });
  await wait(50);
  assert.equal(JSON.parse(w.localStorage.getItem("model")), "vulkan");
  assert.ok(
    calls.some(([name, args]) => name === "warmup_engines" && args.model === "vulkan"),
    "Should pre-warm Vulkan GPU server on startup",
  );
  assert.match(w.document.body.textContent, /AMD Radeon RX 9070 XT/);
});

test("macOS: permissions, shortcut names, call sound and the text model", async (t) => {
  const permissions = { microphone: "ask", accessibility: false, screen: false };
  const hw = {
    platform: "macos",
    arch: "aarch64",
    free: 100e9,
    ram: 16 * 2 ** 30,
    cores: 8,
    ready: ["small"],
    engines: {
      vulkan: false,
      qwen: false,
      qwenEngine: true,
      ffmpeg: false,
      screenVideo: true,
      metal: true,
      gpuName: "Apple M2",
    },
    models: [
      { id: "small", name: "Whisper Small", file: "ggml-small.bin", ram: 8, bytes: 487601967 },
    ],
    textModel: { id: "qwen", name: "Qwen 3 4B", file: "qwen.gguf", ram: 8, bytes: 2497281120 },
    textReady: false,
  };
  const { w, calls, click, emit } = await setup(t, {
    hw,
    permissions,
    storage: { model: "small" },
  });
  const text = () => w.document.body.textContent;
  const last = (name) => calls.filter(([n]) => n === name).at(-1)?.[1];

  assert.equal(last("configure_hotkeys").holdHotkey, "ctrl+cmd");
  await click("Home");
  assert.match(text(), /Control.*Command/);
  assert.match(text(), /Apple M2/);
  assert.match(text(), /What your Mac needs to allow/);
  await click("Allow");
  assert.equal(last("request_permission").kind, "microphone");

  // Another app's shortcut that starts with the same keys throws the recording away.
  await emit("hold", true);
  await emit("hold-cancel");
  assert.ok(calls.some(([n]) => n === "discard"));
  assert.ok(!calls.some(([n]) => n === "transcribe"));

  await click("Meetings");
  assert.match(text(), /Include system audio/);
  assert.doesNotMatch(text(), /install FFmpeg/);

  await click("Settings");
  assert.match(text(), /2\.5 GB download/);
  await click("Download");
  assert.equal(last("download").id, "qwen");
});

test("a failed or stuck dictation says so", async (t) => {
  let answer = () => Promise.reject("The speech engine stopped.");
  const hw = {
    platform: "windows", arch: "x86_64", free: 300e9, ram: 16 * 2 ** 30, cores: 8, ready: ["tiny"],
    engines: { vulkan: false, vulkanLarge: false, qwen: false, ffmpeg: true },
    devices: [], drives: [], legacyAvailable: false,
    models: [{ id: "tiny", name: "Whisper Tiny", file: "ggml-tiny.bin", note: "", ram: 4, bytes: 1 }],
  };
  const { w, emit, calls } = await setup(t, {
    storage: { model: "tiny" },
    hw,
    transcribe: () => answer(),
  });
  const bar = () => calls.filter(([n]) => n === "dock_state").at(-1)[1].state;
  const banner = () => w.document.querySelector(".error")?.textContent || "";
  const dictate = async () => {
    await emit("dock-action", "dictate");
    await emit("dock-action", "dictate");
  };
  await wait(60);

  await dictate();
  assert.equal(bar().status, "error");
  assert.equal(bar().message, "Something went wrong");
  assert.match(banner(), /Something went wrong\. The speech engine stopped\./);

  // Trying again works, and tells the app how fast this model is.
  answer = async () => "All good now";
  const retry = [...w.document.querySelectorAll("button")].find((b) => /^Try again/.test(b.textContent.trim()));
  retry.click();
  await wait(60);
  assert.equal(banner(), "");

  // From here on the window's clock runs 20 times faster.
  const clock = w.setTimeout.bind(w);
  w.setTimeout = (fn, ms, ...rest) => clock(fn, (ms || 0) / 20, ...rest);
  answer = () => new Promise(() => {});
  await dictate();
  for (let i = 0; i < 100 && bar().status !== "error"; i++) await wait(20);
  const said = calls.filter(([n]) => n === "dock_state").map(([, a]) => a.state.message);
  assert.ok(said.includes("Still working…"), said.join(", "));
  assert.equal(said.at(-1), "Something went wrong");
  assert.match(banner(), /still here, so you can try again/);
});

test("says when the biggest model would run on the processor", async (t) => {
  const big = {
    platform: "windows", arch: "x86_64", free: 300e9, ram: 32 * 2 ** 30, cores: 20, ready: ["large-v3-turbo"],
    devices: [], drives: [], legacyAvailable: false,
    models: [{ id: "large-v3-turbo", name: "Whisper Large v3 Turbo", file: "ggml-large-v3-turbo.bin", note: "", ram: 16, bytes: 1 }],
  };
  const engines = { vulkan: false, vulkanLarge: false, qwen: false, ffmpeg: true };
  for (const [vulkanServer, gpuName] of [[false, ""], [true, "AMD Radeon RX 9070 XT"]]) {
    await t.test(gpuName || "no graphics card", async (t) => {
      const { w, click } = await setup(t, {
        storage: { model: "large-v3-turbo" },
        hw: { ...big, engines: { ...engines, vulkanServer, gpuName } },
      });
      await click("Settings");
      assert.equal(/Slow here: no graphics card found/.test(w.document.body.textContent), !vulkanServer);
    });
  }
});

test("floating dock renders copy prompt and fires copy/dismiss actions", async (t) => {
  const { w, calls, emit } = await setup(t, { dock: true });
  await emit("dock-state", {
    status: "copy_prompt",
    theme: "Glass",
    position: "bottom",
    message: "Not pasted — copy?",
  });
  assert.ok(w.document.querySelector(".pill-capsule.prompt-mode"));
  assert.match(w.document.querySelector(".pill-prompt").textContent, /Not pasted — copy\?/);

  w.document.querySelector(".pill-copy-btn").click();
  await wait(20);
  assert.ok(
    calls.some(([name, args]) => name === "dock_action" && args.action === "copy_last"),
  );

  w.document.querySelector(".pill-dismiss-btn").click();
  await wait(20);
  assert.ok(
    calls.some(([name, args]) => name === "dock_action" && args.action === "dismiss_copy"),
  );
});

test("prompts to copy only when dictation is not pasted into a text field", async (t) => {
  let pasteResult = { status: "not_pasted", message: "No text field selected" };
  const hw = {
    platform: "windows",
    arch: "x86_64",
    free: 300e9,
    ram: 16 * 2 ** 30,
    cores: 8,
    ready: ["tiny"],
    engines: { vulkan: false, vulkanLarge: false, qwen: false, ffmpeg: true },
    devices: [],
    drives: [],
    legacyAvailable: false,
    models: [{ id: "tiny", name: "Whisper Tiny", file: "ggml-tiny.bin", note: "", ram: 4, bytes: 1 }],
  };
  const { w, calls, emit } = await setup(t, {
    storage: { model: "tiny", dockPos: "off" },
    hw,
    transcript: "A very long dictation you do not want to lose",
    pasteText: () => pasteResult,
  });
  // Simulate dictation while another app (not WhisperLM) is focused.
  w.document.hasFocus = () => false;
  const bar = () => calls.filter(([n]) => n === "dock_state").at(-1)[1].state;
  const dictate = async () => {
    await emit("dock-action", "dictate");
    await emit("dock-action", "dictate");
  };
  await wait(60);

  // 1. Not in a text field -> temporarily reveals bar with copy prompt, does not touch clipboard yet.
  await dictate();
  assert.equal(bar().status, "copy_prompt");
  assert.equal(bar().message, "Not pasted — copy?");
  assert.equal(bar().position, "bottom");
  assert.ok(!calls.some(([n]) => n === "copy_text"));
  assert.ok(
    calls.some(([n, a]) => n === "configure_dock" && a.position === "bottom"),
  );

  // Clicking Copy copies the full transcript and flashes Copied.
  await emit("dock-action", "copy_last");
  assert.ok(
    calls.some(
      ([n, a]) => n === "copy_text" && a.text === "A very long dictation you do not want to lose",
    ),
  );
  assert.equal(bar().status, "done");
  assert.equal(bar().message, "Copied");

  // 2. Dismissing skips copying cleanly.
  const copyCountBeforeDismiss = calls.filter(([n]) => n === "copy_text").length;
  await dictate();
  assert.equal(bar().status, "copy_prompt");
  await emit("dock-action", "dismiss_copy");
  assert.equal(bar().status, "idle");
  assert.equal(calls.filter(([n]) => n === "copy_text").length, copyCountBeforeDismiss);

  // 3. Normal paste into a text field -> never shows copy prompt.
  pasteResult = { status: "pasted" };
  await dictate();
  assert.equal(bar().status, "done");
  assert.equal(bar().message, "Done");
});

test("mutes background sound during Windows dictation by default, never during meetings", async (t) => {
  const hw = {
    platform: "windows",
    arch: "x86_64",
    free: 300e9,
    ram: 16 * 2 ** 30,
    cores: 8,
    ready: ["tiny"],
    engines: { vulkan: false, vulkanLarge: false, qwen: false, ffmpeg: true },
    devices: [],
    drives: [],
    legacyAvailable: false,
    models: [{ id: "tiny", name: "Whisper Tiny", file: "ggml-tiny.bin", note: "", ram: 4, bytes: 1 }],
  };
  const { w, calls, click, emit } = await setup(t, {
    storage: { model: "tiny" },
    hw,
  });
  const lastStart = () => calls.filter(([n]) => n === "start").at(-1)?.[1];

  // Dictation on Windows defaults to muting background audio after the start chime.
  await emit("dock-action", "dictate");
  assert.equal(lastStart().muteBackground, true);
  assert.equal(lastStart().muteDelayMs, 140);
  await emit("dock-action", "dictate");

  // Meeting recording must never mute background audio.
  await click("Meetings");
  await click("Record meeting");
  assert.equal(lastStart().muteBackground, false);
  await click("Stop recording");

  // Turning off the setting disables muting on dictation.
  await click("Settings");
  const muteBox = [...w.document.querySelectorAll("label.check")]
    .find((l) => l.textContent.includes("Mute background sound"))
    ?.querySelector("input");
  assert.ok(muteBox, "Mute background sound checkbox should appear on Windows");
  assert.equal(muteBox.checked, true);
  muteBox.click();
  await wait(25);
  await emit("dock-action", "dictate");
  assert.equal(lastStart().muteBackground, false);
  await emit("dock-action", "dictate");
});

test("prominent Launch with Computer card auto-enables on installed copy and handles OS blocks", async (t) => {
  const hw = {
    platform: "windows",
    arch: "x86_64",
    free: 5e9,
    ram: 16 * 2 ** 30,
    cores: 8,
    ready: ["tiny"],
    engines: { vulkan: false, vulkanLarge: false, qwen: false, ffmpeg: true },
    devices: [],
    drives: [],
    legacyAvailable: false,
    startup: {
      supported: true,
      installed: true,
      enabled: false,
      blockedByOs: false,
      detail: "Not set to launch at sign-in yet.",
    },
    models: [{ id: "tiny", name: "Whisper Tiny", file: "ggml-tiny.bin", note: "", ram: 4, bytes: 1 }],
  };
  const { w, calls, click } = await setup(t, { hw });
  await wait(40);

  // Installed copy automatically registers launch at startup on first run.
  assert.ok(
    calls.some(([n, a]) => n === "set_startup_enabled" && a.enabled === true),
    "Installed app should auto-enable startup on first launch",
  );
  assert.ok(w.document.querySelector(".startup-card.startup-on"));
  assert.match(w.document.querySelector(".startup-card").textContent, /On · Starts in background/);

  // User can explicitly toggle startup off, highlighting the Off status clearly.
  await click("Turn off");
  assert.ok(calls.some(([n, a]) => n === "set_startup_enabled" && a.enabled === false));
  assert.ok(w.document.querySelector(".startup-card.startup-off"));
  assert.match(w.document.querySelector(".startup-card").textContent, /Off · Not starting automatically/);
});

test("floating bar opacity slider down to 0%, disabled hover buttons, and pulsing blue vs amber target badges", async (t) => {
  const { w, emit } = await setup(t, { dock: true });

  // Opacity 0% + hoverButtons off -> completely invisible ghost at idle with no hover controls.
  await emit("dock-state", {
    status: "idle",
    theme: "Midnight",
    position: "bottom",
    idleOpacity: 0,
    hoverButtons: false,
  });
  assert.ok(w.document.querySelector(".pill-hit-pad.ghost"));
  assert.equal(w.document.querySelector(".pill-hover-group"), null);
  assert.equal(w.document.querySelector(".pill-capsule").style.opacity, "0");

  // Hovering does not expand buttons when hoverButtons is false.
  w.document.querySelector(".pill-anchor").dispatchEvent(new w.MouseEvent("mouseover", { bubbles: true }));
  await wait(80);
  assert.equal(w.document.querySelector(".pill-tip"), null);

  // Recording into an editable Chrome field -> pulsing blue target-ready + "Typing in Chrome".
  await emit("dock-state", {
    status: "recording",
    theme: "Midnight",
    position: "bottom",
    idleOpacity: 0,
    hoverButtons: false,
    targetState: "editable",
    targetApp: "Chrome",
  });
  assert.ok(w.document.querySelector(".pill-capsule.target-ready"));
  assert.match(w.document.querySelector(".pill-live-badge.ready").textContent, /Typing in Chrome/);

  // Live transcript event updates the badge cleanly while speaking.
  await emit("live-transcript", { text: "Shipping version three tonight", chunk: "Shipping version three tonight", typed: false });
  assert.match(w.document.querySelector(".pill-live-badge.ready").textContent, /Shipping version three tonight/);

  // Recording outside a text box -> calm amber warning badge immediately.
  await emit("dock-state", {
    status: "recording",
    theme: "Midnight",
    position: "bottom",
    targetState: "not_editable",
    targetApp: "Desktop",
  });
  assert.ok(w.document.querySelector(".pill-capsule.target-none"));
  assert.match(w.document.querySelector(".pill-live-badge.warn").textContent, /No text field · will copy/);
});

test("dictation shows caret beacon, passes targetHwnd, and avoids double-pasting alreadyTyped phrases", async (t) => {
  const hw = {
    platform: "windows",
    arch: "x86_64",
    free: 5e9,
    ram: 16 * 2 ** 30,
    cores: 8,
    ready: ["tiny"],
    engines: { vulkan: false, vulkanLarge: false, qwen: false, ffmpeg: true },
    devices: [],
    drives: [],
    legacyAvailable: false,
    models: [{ id: "tiny", name: "Whisper Tiny", file: "ggml-tiny.bin", note: "", ram: 4, bytes: 1 }],
  };
  const { w, calls, emit } = await setup(t, {
    storage: { model: "tiny" },
    hw,
    transcript: "First phrase already typed second phrase at the end",
    finish: () => ({
      seconds: 7,
      hasVideo: false,
      preTranscribed: "First phrase already typed",
      alreadyTyped: "First phrase already typed",
    }),
  });
  w.document.hasFocus = () => false;
  await wait(40);

  await emit("dock-action", "dictate");
  assert.ok(
    calls.some(([n, a]) => n === "caret_indicator" && a.visible === true && a.x === 400 && a.y === 260),
    "Should show pulsing caret indicator when editable caret rect is available",
  );
  await emit("dock-action", "dictate");

  const pasteCall = calls.filter(([n]) => n === "paste_text").at(-1);
  assert.ok(pasteCall, "Should paste remaining untyped tail");
  assert.equal(pasteCall[1].text, "second phrase at the end");
  assert.equal(pasteCall[1].targetHwnd, 101);
  assert.ok(
    calls.filter(([n]) => n === "caret_indicator").at(-1)[1].visible === false,
    "Should hide caret indicator after paste",
  );
});

test("in-app updater checks for updates, shows Update now banner, snoozes and installs cleanly", async (t) => {
  const available = {
    currentVersion: "0.3.0",
    version: "0.3.1",
    tagName: "v0.3.1",
    releaseNotes: "Bug fixes and speedups",
    assetName: "WhisperLM-Setup.exe",
    downloadUrl: "https://github.com/sha-git-dev/whisper-lm/releases/download/v0.3.1/WhisperLM-Setup.exe",
    sizeBytes: 25_000_000,
    sha256: "abc123",
    htmlUrl: "https://github.com/sha-git-dev/whisper-lm/releases/tag/v0.3.1",
    canAutoInstall: true,
  };
  const { w, calls, click } = await setup(t, {
    updateInfo: available,
  });

  // Manual check in Settings immediately reveals the Update banner & Update button.
  await click("Check for updates");
  assert.ok(w.document.querySelector(".update-banner"), "Update banner should show");
  assert.match(w.document.querySelector(".update-banner").textContent, /v0\.3\.1 is available/);

  // Clicking Later snoozes the banner while keeping the Update button inside Settings.
  await click("Later");
  assert.equal(w.document.querySelector(".update-banner"), null);
  assert.match(w.document.querySelector(".update-card").textContent, /Update to v0\.3\.1/);

  // Clicking Update triggers install_update with the verified release metadata.
  await click("Update to v0.3.1");
  const installCall = calls.find(([n]) => n === "install_update");
  assert.ok(installCall, "install_update should be invoked");
  assert.equal(installCall[1].info.version, "0.3.1");
});
