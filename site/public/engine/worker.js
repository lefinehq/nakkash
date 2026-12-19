// One nakkash engine (wasm) per worker, drawing straight into its own OffscreenCanvas.
// Built from the spike branch spike/wasm (b001ca07), crates/nakkash-web.
import init, { Editor } from './pkg/nakkash_web.js';
const ready = init();
let ed = null, cv = null, ctx = null, scale = 0.5;
const open = (text) => { ed?.free(); ed = new Editor(text); ed.compile(); };
self.onmessage = async ({ data: m }) => {
  await ready;
  try {
    if (m.type === 'init') { cv = m.canvas; ctx = cv.getContext('2d'); scale = m.scale; const t = performance.now(); open(m.text); self.postMessage({ type: 'ready', ms: performance.now() - t, w: ed.width(), h: ed.height(), fps: ed.fps(), frames: ed.frames() }); }
    else if (m.type === 'open') { const t = performance.now(); open(m.text); self.postMessage({ type: 'opened', seq: m.seq, ms: performance.now() - t, frames: ed.frames(), fps: ed.fps(), w: ed.width(), h: ed.height() }); }
    else if (m.type === 'frame') {
      const t = performance.now(); const px = ed.render(m.frame, scale, true); const ms = performance.now() - t;
      const w = Math.max(1, Math.ceil(ed.width() * scale)), h = Math.max(1, Math.ceil(ed.height() * scale));
      if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
      ctx.putImageData(new ImageData(new Uint8ClampedArray(px.buffer, px.byteOffset, w * h * 4), w, h), 0, 0);
      self.postMessage({ type: 'drawn', seq: m.seq, frame: m.frame, ms });
    }
    else if (m.type === 'edit') { const t = performance.now(); ed.edit(m.line); self.postMessage({ type: 'edited', seq: m.seq, ms: performance.now() - t, text: ed.text() }); }
    else if (m.type === 'vary') { const t = performance.now(); const made = JSON.parse(ed.vary(JSON.stringify({ seed: m.seed, palette: {}, look: {}, timing: {}, apart: false, count: m.count, ...(m.extra || {}) }))); self.postMessage({ type: 'varied', seq: m.seq, ms: performance.now() - t, made }); }
    // d2d: where a text layer's pixels are. Render the frame small, blank the layer, render again, restore; the box is the diff.
    else if (m.type === 'bbox') {
      const t = performance.now(), s = m.scale || 0.25; const w = Math.max(1, Math.ceil(ed.width() * s)), h = Math.max(1, Math.ceil(ed.height() * s));
      const a = ed.render(m.frame, s, true).slice(); ed.edit(`${m.layer} text=" "`); const b = ed.render(m.frame, s, true); ed.edit(`${m.layer} text="${m.value}"`);
      let x0 = w, y0 = h, x1 = -1, y1 = -1;
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const i = (y * w + x) * 4; if (Math.abs(a[i] - b[i]) + Math.abs(a[i + 1] - b[i + 1]) + Math.abs(a[i + 2] - b[i + 2]) > 36) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; } }
      self.postMessage({ type: 'box', seq: m.seq, ms: performance.now() - t, box: x1 < 0 ? null : { x0: x0 / w, y0: y0 / h, x1: (x1 + 1) / w, y1: (y1 + 1) / h } });
    }
    else if (m.type === 'text') self.postMessage({ type: 'text', seq: m.seq, text: ed.text() });
  } catch (err) { self.postMessage({ type: 'error', seq: m.seq, message: String(err?.message ?? err) }); }
};
