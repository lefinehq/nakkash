// Byte ranges for the site's films. Workers static assets answer a Range request with the whole file (200), and
// Safari will not play a video from a server that ignores Range. This runs only for /media/* and /titles/*
// (assets.run_worker_first); every other path is the plain asset.
export default {
  async fetch(request, env) {
    const range = request.headers.get("range");
    if (!range || (request.method !== "GET" && request.method !== "HEAD")) return env.ASSETS.fetch(request);
    const fwd = new Headers(request.headers);
    fwd.delete("range");
    fwd.delete("if-range");
    fwd.set("accept-encoding", "identity");
    const res = await env.ASSETS.fetch(new Request(request.url, { method: "GET", headers: fwd }));
    const m = /^bytes=(\d*)-(\d*)$/.exec(range.trim());
    if (res.status !== 200 || !res.body || res.headers.has("content-encoding") || !m || (!m[1] && !m[2])) return res;
    // The asset's length: its header, or the body itself when the asset comes without one.
    let size = Number(res.headers.get("content-length"));
    let whole = null;
    if (!(size > 0)) {
      whole = await res.arrayBuffer();
      size = whole.byteLength;
    }
    let start, end;
    if (m[1]) {
      start = Number(m[1]);
      end = m[2] ? Math.min(size - 1, Number(m[2])) : size - 1;
    } else {
      start = Math.max(0, size - Number(m[2]));
      end = size - 1;
    }
    const out = new Headers(res.headers);
    out.set("accept-ranges", "bytes");
    if (start >= size || start > end) {
      if (!whole) await res.body.cancel();
      out.set("content-range", `bytes */${size}`);
      out.delete("content-length");
      return new Response(null, { status: 416, headers: out });
    }
    const len = end - start + 1;
    out.set("content-range", `bytes ${start}-${end}/${size}`);
    out.set("content-length", String(len));
    if (request.method === "HEAD") {
      if (!whole) await res.body.cancel();
      return new Response(null, { status: 206, headers: out });
    }
    if (whole) return new Response(whole.slice(start, end + 1), { status: 206, headers: out });
    const fixed = new FixedLengthStream(len);
    let pos = 0;
    const cut = new TransformStream({
      transform(chunk, ctl) {
        const a = pos;
        pos += chunk.byteLength;
        if (pos > start && a <= end) ctl.enqueue(chunk.subarray(Math.max(0, start - a), Math.min(chunk.byteLength, end + 1 - a)));
        if (pos > end) ctl.terminate();
      },
    });
    res.body.pipeThrough(cut).pipeTo(fixed.writable).catch(() => {});
    return new Response(fixed.readable, { status: 206, headers: out });
  },
};
