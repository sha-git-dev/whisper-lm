(() => {
  const REPO_OWNER = "sharif-git-dev";
  const REPO_NAME = "whisper-lm";
  const RELEASE_FALLBACK_URL = `https://github.com/${REPO_OWNER}/${REPO_NAME}/releases/latest`;
  const ASSET_DIRECT_URL = `https://github.com/${REPO_OWNER}/${REPO_NAME}/releases/latest/download/WhisperLM-Setup.exe`;
  const PORTABLE_DIRECT_URL = `https://github.com/${REPO_OWNER}/${REPO_NAME}/releases/latest/download/WhisperLM-Windows-x64.zip`;

  // 1. WebAudio tactile Wispr-style "pop" sound cue (mirrors sound.py synthesis cleanly)
  let audioCtx = null;
  function playPopSound() {
    try {
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (!Ctx) return;
      if (!audioCtx) audioCtx = new Ctx();
      if (audioCtx.state === "suspended") audioCtx.resume();

      const now = audioCtx.currentTime;
      const osc = audioCtx.createOscillator();
      const osc2 = audioCtx.createOscillator();
      const gain = audioCtx.createGain();
      const gain2 = audioCtx.createGain();

      osc.type = "sine";
      osc.frequency.setValueAtTime(250, now);
      osc.frequency.exponentialRampToValueAtTime(650, now + 0.052);

      osc2.type = "sine";
      osc2.frequency.setValueAtTime(500, now);
      osc2.frequency.exponentialRampToValueAtTime(1300, now + 0.052);

      gain.gain.setValueAtTime(0.001, now);
      gain.gain.linearRampToValueAtTime(0.18, now + 0.005);
      gain.gain.exponentialRampToValueAtTime(0.0008, now + 0.11);

      gain2.gain.setValueAtTime(0.001, now);
      gain2.gain.linearRampToValueAtTime(0.04, now + 0.005);
      gain2.gain.exponentialRampToValueAtTime(0.0008, now + 0.085);

      osc.connect(gain);
      osc2.connect(gain2);
      gain.connect(audioCtx.destination);
      gain2.connect(audioCtx.destination);

      osc.start(now);
      osc2.start(now);
      osc.stop(now + 0.12);
      osc2.stop(now + 0.12);
    } catch (_) {
      // Audio playback skipped cleanly if blocked by browser policy
    }
  }

  // 2. Scroll Progress & Intersection Reveal
  const scrollBar = document.getElementById("scrollProgress");
  window.addEventListener(
    "scroll",
    () => {
      const maxScroll = document.documentElement.scrollHeight - window.innerHeight;
      const pct = maxScroll > 0 ? Math.min(100, (window.scrollY / maxScroll) * 100) : 0;
      if (scrollBar) scrollBar.style.width = `${pct}%`;
    },
    { passive: true }
  );

  const revealObs = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("visible");
          revealObs.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.12 }
  );
  document.querySelectorAll(".reveal").forEach((el) => revealObs.observe(el));

  // Film: the black pill (or a click on the picture) starts it, then the browser's controls take over
  const film = document.getElementById("filmVideo");
  const filmPlay = document.getElementById("filmPlay");
  if (film && filmPlay) {
    film.controls = false;
    filmPlay.hidden = false;
    const startFilm = () => film.play().catch(() => {});
    film.addEventListener("play", () => {
      filmPlay.hidden = true;
      film.controls = true;
    });
    film.addEventListener("click", () => {
      if (!film.controls) startFilm();
    });
    filmPlay.addEventListener("click", startFilm);
    // From the hero: let the page finish scrolling, or the first joke is over before you get there
    document.getElementById("heroFilmLink")?.addEventListener("click", () => {
      if (film.paused) setTimeout(startFilm, 700);
    });
  }

  // 3. Bento Card Cursor Spotlight
  document.querySelectorAll(".bento-card").forEach((card) => {
    card.addEventListener("pointermove", (e) => {
      const rect = card.getBoundingClientRect();
      card.style.setProperty("--mx", `${e.clientX - rect.left}px`);
      card.style.setProperty("--my", `${e.clientY - rect.top}px`);
    });
  });

  // 4. Pipeline Stage Sequential Glow Animation
  const nodes = Array.from(document.querySelectorAll(".pipeline-node"));
  let litIndex = 0;
  setInterval(() => {
    nodes.forEach((n, idx) => n.classList.toggle("lit", idx === litIndex));
    litIndex = (litIndex + 1) % Math.max(1, nodes.length);
  }, 1150);

  // 5. Hero demo: replica of the app's floating bar (same envelope + bar math as ui.py)
  const heroBar = document.getElementById("heroPill");
  const barEls = Array.from(document.querySelectorAll("#heroPill .wl-b"));
  const heroTip = document.getElementById("heroTip");
  const editorOut = document.getElementById("heroEditorText");
  const demoBtn = document.getElementById("heroDemoTrigger");
  const statusEl = document.getElementById("stageStatusText");
  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  const DEMOS = {
    en: {
      raw: "uh hey team let's deploy the release tonight after QA finishes testing...",
      clean: "Hey team, let's deploy the release tonight after QA finishes testing.",
      langLabel: "English Only · Beam 5",
    },
  };

  const WEIGHTS = [0.34, 0.48, 0.63, 0.78, 0.92, 1.0, 0.92, 0.78, 0.63, 0.48, 0.34];
  const BAR_W = 2.4;
  const BAR_MAX = 15;
  const barVals = new Array(WEIGHTS.length).fill(0);
  let level = 0;
  let levelTarget = 0;
  let busy = 0;
  let phase = 0;
  let rafId = null;
  let runningDemo = false;

  function setBarState(state) {
    if (heroBar) heroBar.dataset.state = state;
    if (!rafId) rafId = requestAnimationFrame(tickBars);
  }

  function voice(amount) {
    levelTarget = Math.max(levelTarget * 0.4, Math.min(1, amount));
  }

  function tickBars() {
    const state = heroBar ? heroBar.dataset.state : "idle";
    phase += 0.16;
    level += (levelTarget - level) * (levelTarget > level ? 0.55 : 0.2);
    levelTarget *= 0.86;
    busy += ((state === "processing" ? 1 : 0) - busy) * 0.25;
    barEls.forEach((bar, i) => {
      const w = WEIGHTS[i];
      const jitter = 0.84 + 0.16 * Math.sin(phase * (1.3 + 0.17 * i) + i * 1.7);
      const live = Math.min(1, level * 1.7) * w * jitter;
      const frozen = 0.18 + 0.42 * w;
      const target = live * (1 - busy) + frozen * busy;
      barVals[i] += (target - barVals[i]) * (target > barVals[i] ? 0.55 : 0.24);
      const len = Math.max(BAR_W, barVals[i] * BAR_MAX);
      const voiced = Math.min(1, Math.max(0, (len - BAR_W * 1.2) / 3));
      bar.style.height = `${len.toFixed(2)}px`;
      bar.style.opacity = ((0.42 + 0.58 * voiced) * (1 - 0.5 * busy)).toFixed(3);
    });
    const settled = state === "idle" && level < 0.01 && barVals.every((v) => v < 0.01);
    rafId = settled ? null : requestAnimationFrame(tickBars);
  }

  function sleep(ms) {
    return new Promise((res) => setTimeout(res, ms));
  }

  async function runHeroSimulation(withAudio = false) {
    if (runningDemo || !heroBar || !editorOut) return;
    runningDemo = true;
    const scenario = DEMOS.en;
    if (withAudio) playPopSound();
    heroBar.classList.remove("is-hover");

    if (demoBtn) demoBtn.textContent = "Listening... (Ctrl + Win)";
    setBarState("listening");
    if (statusEl) statusEl.textContent = `Recording live · ${scenario.langLabel}`;

    const rawWords = scenario.raw.split(" ");
    editorOut.innerHTML = `<span class="muted-raw"></span><span class="editor-caret"></span>`;
    const span = editorOut.querySelector(".muted-raw");
    await sleep(160);
    for (let i = 0; i < rawWords.length; i++) {
      if (!span) break;
      span.textContent += (i === 0 ? "" : " ") + rawWords[i];
      // Each word is a little burst of voice; longer words carry a bit more energy.
      const energy = 0.5 + Math.min(0.45, rawWords[i].length * 0.05);
      voice(energy);
      await sleep(55);
      voice(energy * 0.8);
      await sleep(70);
    }
    await sleep(180);

    setBarState("processing");
    if (statusEl) statusEl.textContent = "Polishing locally on GPU...";
    await sleep(420);

    setBarState("idle");
    if (statusEl) statusEl.textContent = `Pasted at cursor · ${scenario.langLabel}`;
    if (demoBtn) demoBtn.textContent = "Replay Ctrl + Win Demo";

    editorOut.innerHTML = `<span class="clean-text"></span><span class="editor-caret"></span>`;
    const cleanEl = editorOut.querySelector(".clean-text");
    if (cleanEl && reduceMotion) {
      cleanEl.textContent = scenario.clean;
    } else {
      const chars = Array.from(scenario.clean);
      for (let i = 0; i < chars.length; i++) {
        if (!cleanEl) break;
        cleanEl.textContent += chars[i];
        if (i % 3 === 0) await sleep(18);
      }
    }
    runningDemo = false;
  }

  function hintHoverControls() {
    if (!heroBar || runningDemo) return;
    heroBar.classList.add("is-hover");
    setTimeout(() => heroBar.classList.remove("is-hover"), 1800);
  }

  if (demoBtn) demoBtn.addEventListener("click", () => runHeroSimulation(true));
  ["heroCapsule", "heroMic"].forEach((id) => {
    const el = document.getElementById(id);
    if (el) el.addEventListener("click", () => runHeroSimulation(true));
  });
  const heroRec = document.getElementById("heroRec");
  if (heroRec && heroTip && heroBar) {
    heroRec.addEventListener("mouseenter", () => {
      heroBar.classList.add("tip-rec");
      heroTip.innerHTML = "Record meeting";
    });
    heroRec.addEventListener("mouseleave", () => {
      heroBar.classList.remove("tip-rec");
      heroTip.innerHTML = "Dictate <b>Ctrl + Win</b>";
    });
    heroRec.addEventListener("click", () => {
      playPopSound();
      if (statusEl) statusEl.textContent = "Meeting recording starts from the bar in the app";
    });
  }

  // Play once when the stage first scrolls into view, then show the hover controls briefly.
  const stage = document.querySelector(".hero-stage");
  if (stage) {
    const stageObs = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          stageObs.disconnect();
          setTimeout(async () => {
            await runHeroSimulation(false);
            setTimeout(hintHoverControls, 900);
          }, 500);
        }
      },
      { threshold: 0.45 }
    );
    stageObs.observe(stage);
  }

  // 6. Hotkey & Pop Preview Card
  const keyCtrl = document.getElementById("demoKeyCtrl");
  const keyWin = document.getElementById("demoKeyWin");
  const popPreviewBtn = document.getElementById("popPreviewBtn");
  const hotkeyModeTxt = document.getElementById("hotkeyModeText");

  function pulseKeys(doubleTap = false) {
    if (!keyCtrl || !keyWin) return;
    playPopSound();
    keyCtrl.classList.add("pressed");
    keyWin.classList.add("pressed");
    if (hotkeyModeTxt) {
      hotkeyModeTxt.textContent = doubleTap ? "Double-tap locked · Hands-free recording" : "Holding Ctrl + Win · Recording...";
    }
    setTimeout(() => {
      keyWin.classList.remove("pressed");
      if (!doubleTap) keyCtrl.classList.remove("pressed");
    }, 340);
    if (doubleTap) {
      setTimeout(() => keyWin.classList.add("pressed"), 420);
      setTimeout(() => {
        keyWin.classList.remove("pressed");
        keyCtrl.classList.remove("pressed");
      }, 640);
    }
  }

  if (popPreviewBtn) {
    popPreviewBtn.addEventListener("click", () => pulseKeys(false));
  }
  setInterval(() => {
    if (document.visibilityState === "visible" && keyCtrl && !keyCtrl.classList.contains("pressed")) {
      keyCtrl.classList.add("pressed");
      keyWin && keyWin.classList.add("pressed");
      setTimeout(() => {
        keyCtrl.classList.remove("pressed");
        keyWin && keyWin.classList.remove("pressed");
      }, 520);
    }
  }, 3600);

  // 7. Interactive Meeting Hub Card (Summary / Cleaned / Original)
  const MEETING_VIEWS = {
    summary: `
      <div class="summary-heading">Overview</div>
      <div>Reviewed launch readiness and confirmed staging API deployment cut latency by 30%.</div>
      <div class="summary-heading">Action Items</div>
      <div>• Speaker 2 to publish migration guide before QA sign-off tomorrow.</div>
    `,
    cleaned: `
      <div><span class="speaker-tag">[00:04] You:</span> Hey everyone, let's review the launch checklist.</div>
      <div style="margin-top:6px"><span class="speaker-tag">[00:14] Speaker 1:</span> Backend API is on staging and latency dropped 30%.</div>
      <div style="margin-top:6px"><span class="speaker-tag">[00:26] Speaker 2:</span> I'll finish the migration guide today for QA tomorrow.</div>
    `,
    raw: `
      <div><span class="speaker-tag">[00:04] You:</span> um hey everyone let's review the launch checklist</div>
      <div style="margin-top:6px"><span class="speaker-tag">[00:14] Speaker 1:</span> yeah backend api is on staging latency dropped 30 percent</div>
      <div style="margin-top:6px"><span class="speaker-tag">[00:26] Speaker 2:</span> i'll finish the migration guide today so qa can verify tomorrow</div>
    `,
  };

  const meetingBody = document.getElementById("meetingPreviewBody");
  const meetingSegBtns = Array.from(document.querySelectorAll("[data-mview]"));
  meetingSegBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      const mode = btn.getAttribute("data-mview");
      meetingSegBtns.forEach((b) => b.classList.toggle("active", b === btn));
      if (meetingBody && mode && MEETING_VIEWS[mode]) {
        meetingBody.innerHTML = MEETING_VIEWS[mode];
      }
    });
  });

  // 9. Copy Install Command Button
  const copyBtn = document.getElementById("copyInstallBtn");
  const installCmd = document.getElementById("installCmdBox");
  if (copyBtn && installCmd && navigator.clipboard) {
    copyBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(installCmd.textContent.trim());
        copyBtn.textContent = "Copied!";
        setTimeout(() => (copyBtn.textContent = "Copy Command"), 1400);
      } catch (_) {}
    });
  }

  // 9b. Support section: one coin at a time, with copy. Without JS every panel stays visible.
  const coinTabs = document.querySelector(".coin-tabs:not(.rust-tabs)");
  if (coinTabs) {
    const tabs = Array.from(coinTabs.querySelectorAll(".coin-tab"));
    const panels = Array.from(document.querySelectorAll(".coin-panel"));
    const pickCoin = (key) => {
      tabs.forEach((t) => t.setAttribute("aria-pressed", String(t.dataset.coin === key)));
      panels.forEach((p) => (p.hidden = p.id !== `coin-${key}`));
    };
    tabs.forEach((t) => t.addEventListener("click", () => pickCoin(t.dataset.coin)));
    panels.forEach((panel) => {
      const btn = panel.querySelector(".coin-copy");
      btn.hidden = false;
      btn.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(panel.dataset.address);
          btn.textContent = "Copied";
        } catch (_) {
          window.getSelection().selectAllChildren(panel.querySelector(".coin-address"));
          btn.textContent = "Press Ctrl + C";
        }
        setTimeout(() => (btn.textContent = "Copy address"), 1600);
      });
    });
    coinTabs.hidden = false;
    pickCoin(tabs[0].dataset.coin);
  }

  // The four designs of the Rust preview
  const lookTabs = document.getElementById("lookTabs");
  const lookShot = document.getElementById("lookShot");
  if (lookTabs && lookShot) {
    const tabs = [...lookTabs.querySelectorAll("[data-look]")];
    const wanted = (look) => `rust/${look}.webp`;
    lookTabs.hidden = false;
    lookTabs.addEventListener("pointerenter", () => tabs.forEach((t) => (new Image().src = wanted(t.dataset.look))), { once: true });
    tabs.forEach((tab) =>
      tab.addEventListener("click", () => {
        tabs.forEach((t) => t.setAttribute("aria-pressed", String(t === tab)));
        lookShot.src = wanted(tab.dataset.look);
        lookShot.alt = `The WhisperLM Rust preview in its ${tab.textContent} design: word count, a 30-day chart and recent dictations`;
      }),
    );
  }

  // 10. Dynamic Latest GitHub Release Lookup (populates live installer size + version cleanly)
  async function hydrateReleaseLinks() {
    const primaryLinks = document.querySelectorAll("[data-download-cta]");
    const portableLinks = document.querySelectorAll("[data-portable-cta]");
    const metaEl = document.getElementById("releaseLiveMeta");
    primaryLinks.forEach((a) => (a.href = ASSET_DIRECT_URL));
    portableLinks.forEach((a) => (a.href = PORTABLE_DIRECT_URL));

    try {
      const res = await fetch(`https://api.github.com/repos/${REPO_OWNER}/${REPO_NAME}/releases/latest`, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) throw new Error("Release not fetched");
      const release = await res.json();
      const assets = release.assets || [];
      const exeAsset = assets.find((item) => item.name && item.name.endsWith(".exe"));
      const zipAsset = assets.find((item) => item.name && item.name.endsWith(".zip"));
      const primaryAsset = exeAsset || zipAsset;
      const targetUrl = primaryAsset ? primaryAsset.browser_download_url : release.html_url || RELEASE_FALLBACK_URL;
      primaryLinks.forEach((a) => (a.href = targetUrl));
      if (zipAsset) {
        portableLinks.forEach((a) => (a.href = zipAsset.browser_download_url));
      }

      if (metaEl && primaryAsset) {
        const sizeMb = (primaryAsset.size / (1024 * 1024)).toFixed(1);
        const kindLabel = exeAsset ? "Windows x64 Installer (.exe)" : "Portable x64 Zip";
        const totalDownloads = (exeAsset ? exeAsset.download_count : 0) + (zipAsset ? zipAsset.download_count : 0);
        const dl = totalDownloads >= 100 ? ` · ${totalDownloads.toLocaleString()} downloads` : "";
        metaEl.textContent = `${release.tag_name} · ${kindLabel} (${sizeMb} MB)${dl}`;
      }
    } catch (_) {
      // Keeps valid fallback direct download link cleanly
    }
  }
  hydrateReleaseLinks();

  // A link to one answer in the FAQ also opens it.
  function openLinkedAnswer() {
    const answer = location.hash.length > 1 && document.getElementById(location.hash.slice(1));
    if (answer instanceof HTMLDetailsElement) {
      answer.open = true;
      answer.scrollIntoView({ block: "center" });
    }
  }
  addEventListener("hashchange", openLinkedAnswer);
  openLinkedAnswer();
})();
