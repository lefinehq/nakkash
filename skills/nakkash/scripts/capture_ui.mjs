#!/usr/bin/env node
/**
 * capture_ui.mjs — Zero-dependency headless browser frame and sequence renderer
 * for Nakkash (works with both Bun and Node.js 22+).
 *
 * Drives a single persistent headless Chromium/Chrome process over local CDP:
 *   - Static plate:   bun capture_ui.mjs page.html out.png --width 960 --height 540 --dpr 2
 *   - Sequence (D426): bun capture_ui.mjs page.html frames/ --width 960 --height 540 --dpr 2 --fps 24 --dur 4.0
 *   - Fast lookdev:   bun capture_ui.mjs page.html prev/ --width 960 --height 540 --dpr 2 --fps 24 --dur 4.0 --frames 0,48,95
 *   - Direct encode:  ... --encode mp4   (or --encode mov for transparent RGBA qtrle)
 *
 * In sequence / --frames mode, the HTML page exposes `window.setTime(tSec, frameIndex, totalFrames)`.
 * Numbered PNGs (`00000.png .. NNNNN.png`) play directly in Nakkash 1.1.0 as a `video` layer
 * (`"video":"frames/[00000-00095].png","frame-rate":24`) without intermediate encoding.
 */

import { mkdirSync, writeFileSync, rmSync, existsSync } from "node:fs";
import { spawn, execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { resolve, dirname, join, relative, basename } from "node:path";
import { pathToFileURL } from "node:url";
import { setTimeout as sleep } from "node:timers/promises";

const BROWSER_CANDIDATES = [
  process.env.NAKKASH_CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/Applications/Chromium.app/Contents/MacOS/Chromium",
  "/usr/bin/google-chrome",
  "/usr/bin/google-chrome-stable",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
].filter(Boolean);

function findBrowser() {
  for (const p of BROWSER_CANDIDATES) {
    if (existsSync(p)) return p;
  }
  throw new Error(
    "No headless Chromium/Chrome binary found. Set NAKKASH_CHROME=/path/to/browser"
  );
}

function parseFrameList(raw) {
  return raw
    .split(/[,\s]+/)
    .filter(Boolean)
    .map((s) => {
      const n = Number(s);
      if (!Number.isInteger(n) || n < 0) {
        throw new Error(`Invalid frame index in --frames: ${s}`);
      }
      return n;
    });
}

function parseArgs(argv) {
  const pos = [];
  const opts = {
    width: 1280,
    height: 720,
    dpr: 2,
    fps: 24,
    dur: 0,
    frames: null,
    opaque: false,
    softwareGl: false,
    encode: null,
    classes: [],
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--width" || a === "-w") opts.width = Number(argv[++i]);
    else if (a === "--height" || a === "-h") opts.height = Number(argv[++i]);
    else if (a === "--dpr") opts.dpr = Number(argv[++i]);
    else if (a === "--fps") opts.fps = Number(argv[++i]);
    else if (a === "--dur") opts.dur = Number(argv[++i]);
    else if (a === "--frames") opts.frames = parseFrameList(String(argv[++i] ?? ""));
    else if (a === "--opaque") opts.opaque = true;
    else if (a === "--software-gl") opts.softwareGl = true;
    else if (a === "--encode") opts.encode = String(argv[++i] ?? "").toLowerCase();
    else if (a === "--class") {
      opts.classes.push(...String(argv[++i] ?? "").split(/[,\s]+/).filter(Boolean));
    } else if (a === "--help") {
      pos.length = 0;
      break;
    } else {
      pos.push(a);
    }
  }
  if (pos.length < 2) {
    console.error(
      "Usage: capture_ui.mjs <page.html> <out.png|out_dir/> " +
        "[--width W] [--height H] [--dpr 2] [--fps 24 --dur S] " +
        "[--frames 0,48,95] [--opaque] [--class cls] [--software-gl] [--encode mp4|mov]"
    );
    process.exit(2);
  }
  if (opts.encode && opts.encode !== "mp4" && opts.encode !== "mov") {
    throw new Error(`Unsupported --encode format: ${opts.encode} (expected mp4 or mov)`);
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
      const raw =
        typeof ev.data === "string"
          ? ev.data
          : new TextDecoder().decode(ev.data);
      const msg = JSON.parse(raw);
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
    try {
      this.ws.close();
    } catch {}
  }
}

async function waitForDevTools(port, proc, timeoutMs = 12000) {
  let exitCode = null;
  proc.once("exit", (code, signal) => {
    exitCode = signal ? `signal ${signal}` : `code ${code}`;
  });
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (exitCode !== null) {
      throw new Error(`Headless browser exited early (${exitCode}) before opening CDP`);
    }
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (r.ok) {
        const targets = await r.json();
        const page = targets.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
        if (page) return page.webSocketDebuggerUrl;
      }
    } catch {}
    await sleep(60);
  }
  throw new Error(`Timed out waiting for headless browser CDP on port ${port}`);
}

function encodeSequence(outDir, fps, kind) {
  const stem = basename(outDir).replace(/\/+$/, "") || "capture";
  const outFile = resolve(dirname(outDir), `${stem}.${kind}`);
  const args =
    kind === "mov"
      ? [
          "-y",
          "-v",
          "error",
          "-framerate",
          String(fps),
          "-i",
          join(outDir, "%05d.png"),
          "-c:v",
          "qtrle",
          "-pix_fmt",
          "argb",
          outFile,
        ]
      : [
          "-y",
          "-v",
          "error",
          "-framerate",
          String(fps),
          "-i",
          join(outDir, "%05d.png"),
          "-c:v",
          "libx264",
          "-crf",
          "12",
          "-pix_fmt",
          "yuv420p",
          outFile,
        ];
  execFileSync("ffmpeg", args, { stdio: "inherit" });
  return outFile;
}

async function main() {
  const cfg = parseArgs(process.argv.slice(2));
  const browser = findBrowser();
  const port = 19222 + Math.floor(Math.random() * 10000);
  const profileDir = join(tmpdir(), `nk_cdp_${process.pid}_${port}`);
  mkdirSync(profileDir, { recursive: true });

  const flags = [
    "--headless=new",
    "--no-sandbox",
    "--disable-gpu-sandbox",
    "--hide-scrollbars",
    "--disable-background-timer-throttling",
    "--disable-renderer-backgrounding",
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${profileDir}`,
  ];
  if (cfg.softwareGl) {
    flags.push("--use-gl=angle", "--use-angle=swiftshader");
  }
  flags.push("about:blank");

  const proc = spawn(browser, flags, { stdio: "ignore" });
  const cleanup = () => {
    try {
      proc.kill("SIGKILL");
    } catch {}
    try {
      rmSync(profileDir, { recursive: true, force: true, maxRetries: 6, retryDelay: 50 });
    } catch {}
  };
  process.once("SIGINT", () => {
    cleanup();
    process.exit(130);
  });
  process.once("SIGTERM", () => {
    cleanup();
    process.exit(143);
  });

  let cdp = null;
  try {
    const wsUrl = await waitForDevTools(port, proc);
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

    await cdp.send("Page.navigate", { url: pathToFileURL(cfg.htmlPath).href });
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
    const pxW = Math.round(cfg.width * cfg.dpr);
    const pxH = Math.round(cfg.height * cfg.dpr);
    const isSeq = cfg.dur > 0 || (cfg.frames && cfg.frames.length > 0);

    if (isSeq) {
      const totalFrames =
        cfg.dur > 0
          ? Math.max(1, Math.round(cfg.dur * cfg.fps))
          : Math.max(...cfg.frames) + 1;
      const indices =
        cfg.frames && cfg.frames.length > 0
          ? cfg.frames
          : Array.from({ length: totalFrames }, (_, i) => i);

      mkdirSync(cfg.outTarget, { recursive: true });
      for (const f of indices) {
        const tSec = f / cfg.fps;
        await cdp.send("Runtime.evaluate", {
          awaitPromise: true,
          expression: `(async () => {
            if (typeof window.setTime === 'function') await window.setTime(${tSec}, ${f}, ${totalFrames});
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
        const name = String(f).padStart(5, "0") + ".png";
        writeFileSync(join(cfg.outTarget, name), Buffer.from(shot.data, "base64"));
      }
      const elapsed = ((performance.now() - t0) / 1000).toFixed(2);
      console.log(
        `Captured ${indices.length} frame(s) (${pxW}x${pxH}, ${cfg.opaque ? "RGB" : "RGBA"}) in ${elapsed}s -> ${cfg.outTarget}`
      );
      if (!cfg.frames) {
        const rel = relative(process.cwd(), cfg.outTarget).replace(/\\/g, "/");
        const dirRef = rel && !rel.startsWith("..") ? rel : cfg.outTarget.replace(/\\/g, "/");
        const lastPad = String(totalFrames - 1).padStart(5, "0");
        console.log(
          `Nakkash sequence: {"video":"${dirRef}/[00000-${lastPad}].png","frame-rate":${cfg.fps},"box":[${pxW},${pxH}]}`
        );
        if (cfg.encode) {
          const encoded = encodeSequence(cfg.outTarget, cfg.fps, cfg.encode);
          console.log(`Encoded ${cfg.encode.toUpperCase()} -> ${encoded}`);
        }
      }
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
      console.log(
        `Captured 1 plate (${pxW}x${pxH}, ${cfg.opaque ? "RGB" : "RGBA"}) in ${elapsed}s -> ${cfg.outTarget}`
      );
    }
  } finally {
    if (cdp) cdp.close();
    cleanup();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
