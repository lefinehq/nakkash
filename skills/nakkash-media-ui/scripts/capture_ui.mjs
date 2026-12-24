#!/usr/bin/env bun
/**
 * capture_ui.mjs — Zero-dependency Retina 2x HTML/CSS Static & Live Animated UI Plate Renderer.
 * Drives a single persistent headless Chrome instance over local CDP WebSocket:
 *   - Static mode:   bun capture_ui.mjs page.html out.png --width 1200 --height 800 [--dpr 2]
 *   - Sequence mode: bun capture_ui.mjs page.html out_dir/ --width 1200 --height 800 --fps 24 --dur 2.0 [--dpr 2]
 *
 * In sequence mode, the HTML page exposes `window.setTime(tSeconds, frameIndex, totalFrames)`.
 * Each frame waits two requestAnimationFrame ticks, captures a transparent-background PNG
 * (`omitBackground: true`), and saves `00000.png .. NNNNN.png` ready for `ffmpeg -c:v qtrle -pix_fmt argb`
 * (or H.264 MP4 for opaque full-canvas UI clips).
 */

import { mkdirSync, writeFileSync, rmSync, existsSync } from "node:fs";
import { resolve, dirname } from "node:path";

const CHROME_CANDIDATES = [
  process.env.NAKKASH_CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/Applications/Chromium.app/Contents/MacOS/Chromium",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
].filter(Boolean);

function findChrome() {
  for (const p of CHROME_CANDIDATES) {
    if (existsSync(p)) return p;
  }
  throw new Error("No Chrome/Chromium binary found. Set NAKKASH_CHROME=/path/to/chrome");
}

function parseArgs(argv) {
  const pos = [];
  const opts = { width: 1280, height: 720, dpr: 2, fps: 24, dur: 0, opaque: false, classes: [] };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--width" || a === "-w") opts.width = Number(argv[++i]);
    else if (a === "--height" || a === "-h") opts.height = Number(argv[++i]);
    else if (a === "--dpr") opts.dpr = Number(argv[++i]);
    else if (a === "--fps") opts.fps = Number(argv[++i]);
    else if (a === "--dur") opts.dur = Number(argv[++i]);
    else if (a === "--opaque") opts.opaque = true;
    else if (a === "--class") opts.classes.push(...String(argv[++i]).split(/[,\s]+/).filter(Boolean));
    else pos.push(a);
  }
  if (pos.length < 2) {
    console.error("Usage: bun capture_ui.mjs <page.html> <out.png|out_dir/> [--width W] [--height H] [--dpr 2] [--fps 24 --dur S] [--opaque] [--class cls]");
    process.exit(2);
  }
  return { htmlPath: resolve(pos[0]), outTarget: resolve(pos[1]), ...opts };
}

class CDPClient {
  constructor(wsUrl) {
    this.id = 0;
    this.pending = new Map();
    this.ws = new WebSocket(wsUrl);
    this.ready = new Promise((res, rej) => {
      this.ws.addEventListener("open", () => res());
      this.ws.addEventListener("error", (e) => rej(e));
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(typeof ev.data === "string" ? ev.data : new TextDecoder().decode(ev.data));
      if (msg.id && this.pending.has(msg.id)) {
        const { res, rej } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) rej(new Error(JSON.stringify(msg.error)));
        else res(msg.result);
      }
    });
  }
  async send(method, params = {}) {
    await this.ready;
    const id = ++this.id;
    return new Promise((res, rej) => {
      this.pending.set(id, { res, rej });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() {
    try { this.ws.close(); } catch {}
  }
}

async function waitForDevTools(port, timeoutMs = 10000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (r.ok) {
        const targets = await r.json();
        const page = targets.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
        if (page) return page.webSocketDebuggerUrl;
      }
    } catch {}
    await Bun.sleep(60);
  }
  throw new Error(`Timed out waiting for Chrome CDP on port ${port}`);
}

async function main() {
  const cfg = parseArgs(process.argv.slice(2));
  const chrome = findChrome();
  const port = 19222 + Math.floor(Math.random() * 10000);
  const profileDir = `/tmp/nk_cdp_${process.pid}_${port}`;
  mkdirSync(profileDir, { recursive: true });

  const proc = Bun.spawn(
    [
      chrome,
      "--headless=new",
      "--no-sandbox",
      "--disable-gpu-sandbox",
      "--hide-scrollbars",
      "--disable-background-timer-throttling",
      "--disable-renderer-backgrounding",
      `--remote-debugging-port=${port}`,
      `--user-data-dir=${profileDir}`,
      "about:blank",
    ],
    { stdout: "ignore", stderr: "ignore" }
  );

  let cdp = null;
  try {
    const wsUrl = await waitForDevTools(port);
    cdp = new CDPClient(wsUrl);
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: cfg.width,
      height: cfg.height,
      deviceScaleFactor: cfg.dpr,
      mobile: false,
    });
    if (!cfg.opaque) {
      await cdp.send("Emulation.setDefaultBackgroundColorOverride", {
        color: { r: 0, g: 0, b: 0, a: 0 },
      });
    }

    await cdp.send("Page.navigate", { url: `file://${cfg.htmlPath}` });
    // Wait for document ready + apply optional --class tokens + fonts + images decoded
    const classesJson = JSON.stringify(cfg.classes);
    await cdp.send("Runtime.evaluate", {
      awaitPromise: true,
      expression: `(async () => {
        if (document.readyState !== 'complete') {
          await new Promise(r => window.addEventListener('load', r, { once: true }));
        }
        const cls = ${classesJson};
        if (cls.length && document.documentElement) {
          document.documentElement.classList.add(...cls);
        }
        if (document.fonts && document.fonts.ready) await document.fonts.ready;
        const imgs = Array.from(document.images || []);
        await Promise.all(imgs.map(img => img.complete ? Promise.resolve() : new Promise(r => { img.onload = r; img.onerror = r; })));
        await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
        return true;
      })()`,
    });

    const t0 = performance.now();
    if (cfg.dur > 0) {
      const totalFrames = Math.max(1, Math.round(cfg.dur * cfg.fps));
      mkdirSync(cfg.outTarget, { recursive: true });
      for (let f = 0; f < totalFrames; f++) {
        const tSec = f / cfg.fps;
        await cdp.send("Runtime.evaluate", {
          awaitPromise: true,
          expression: `(async () => {
            if (typeof window.setTime === 'function') window.setTime(${tSec}, ${f}, ${totalFrames});
            await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
            return true;
          })()`,
        });
        const shot = await cdp.send("Page.captureScreenshot", {
          format: "png",
          fromSurface: true,
          omitBackground: !cfg.opaque,
          clip: { x: 0, y: 0, width: cfg.width, height: cfg.height, scale: 1 },
        });
        const buf = Buffer.from(shot.data, "base64");
        const name = String(f).padStart(5, "0") + ".png";
        writeFileSync(`${cfg.outTarget}/${name}`, buf);
      }
      const elapsed = ((performance.now() - t0) / 1000).toFixed(2);
      console.log(`Captured ${totalFrames} Retina ${cfg.dpr}x frames (${cfg.width * cfg.dpr}x${cfg.height * cfg.dpr}, ${cfg.opaque ? "RGB" : "RGBA"}) in ${elapsed}s -> ${cfg.outTarget}`);
    } else {
      mkdirSync(dirname(cfg.outTarget), { recursive: true });
      const shot = await cdp.send("Page.captureScreenshot", {
        format: "png",
        fromSurface: true,
        omitBackground: !cfg.opaque,
        clip: { x: 0, y: 0, width: cfg.width, height: cfg.height, scale: 1 },
      });
      writeFileSync(cfg.outTarget, Buffer.from(shot.data, "base64"));
      const elapsed = ((performance.now() - t0) / 1000).toFixed(2);
      console.log(`Captured 1 Retina ${cfg.dpr}x plate (${cfg.width * cfg.dpr}x${cfg.height * cfg.dpr}, ${cfg.opaque ? "RGB" : "RGBA"}) in ${elapsed}s -> ${cfg.outTarget}`);
    }
  } finally {
    if (cdp) cdp.close();
    try { proc.kill(); } catch {}
    rmSync(profileDir, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
