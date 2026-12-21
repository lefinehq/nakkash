// range.js against a stand-in for the assets binding: byte ranges on a film, everything else passed through.
import assert from "node:assert/strict";
import { test } from "node:test";

// The Workers runtime's FixedLengthStream, which Node lacks: a pass-through that, like the runtime's, fails when the
// bytes written are not the length it was given.
globalThis.FixedLengthStream ??= class extends TransformStream {
  constructor(length) {
    let seen = 0;
    super({
      transform(chunk, ctl) {
        seen += chunk.byteLength;
        ctl.enqueue(chunk);
      },
      flush(ctl) {
        if (seen !== length) ctl.error(new Error(`FixedLengthStream: ${seen} bytes written, ${length} expected`));
      },
    });
  }
};
const { default: worker } = await import("../range.js");

const FILM = Buffer.from(Array.from({ length: 300_000 }, (_, i) => (i * 7) % 251));

/** An assets binding serving FILM at /media/f.mp4, in 64 KiB chunks, with or without its length. */
function assets({ length = true, encoding = null } = {}) {
  const seen = [];
  return {
    seen,
    async fetch(request) {
      seen.push(request);
      if (new URL(request.url).pathname !== "/media/f.mp4") return new Response("not found", { status: 404 });
      const headers = { "content-type": "video/mp4", etag: '"abc"' };
      if (length) headers["content-length"] = String(FILM.length);
      if (encoding) headers["content-encoding"] = encoding;
      let at = 0;
      const body = new ReadableStream({
        pull(ctl) {
          if (at >= FILM.length) return ctl.close();
          ctl.enqueue(new Uint8Array(FILM.subarray(at, at + 65_536)));
          at += 65_536;
        },
      });
      return new Response(body, { headers });
    },
  };
}

const ask = (range, { method = "GET", path = "/media/f.mp4" } = {}) =>
  new Request(`https://example.test${path}`, { method, headers: range ? { range, "if-range": '"abc"' } : {} });

for (const length of [true, false]) {
  const how = length ? "with its length" : "without its length";

  test(`a range ${how} is a 206 of exactly those bytes`, async () => {
    for (const [range, start, end] of [
      ["bytes=0-1", 0, 1],
      ["bytes=100-199", 100, 199],
      ["bytes=70000-200000", 70_000, 200_000],
      ["bytes=299990-", 299_990, 299_999],
      ["bytes=-100", 299_900, 299_999],
      ["bytes=290000-999999", 290_000, 299_999],
    ]) {
      const res = await worker.fetch(ask(range), { ASSETS: assets({ length }) });
      assert.equal(res.status, 206, range);
      assert.equal(res.headers.get("content-range"), `bytes ${start}-${end}/${FILM.length}`, range);
      assert.equal(res.headers.get("content-length"), String(end - start + 1), range);
      assert.equal(res.headers.get("accept-ranges"), "bytes");
      assert.equal(res.headers.get("content-type"), "video/mp4");
      assert.equal(Buffer.compare(Buffer.from(await res.arrayBuffer()), FILM.subarray(start, end + 1)), 0, range);
    }
  });

  test(`a range past the end ${how} is a 416`, async () => {
    const res = await worker.fetch(ask("bytes=300000-"), { ASSETS: assets({ length }) });
    assert.equal(res.status, 416);
    assert.equal(res.headers.get("content-range"), `bytes */${FILM.length}`);
  });
}

test("the asset is asked for whole, unencoded, without the range", async () => {
  const binding = assets();
  await worker.fetch(ask("bytes=0-1"), { ASSETS: binding });
  const [sent] = binding.seen;
  assert.equal(sent.headers.get("range"), null);
  assert.equal(sent.headers.get("if-range"), null);
  assert.equal(sent.headers.get("accept-encoding"), "identity");
});

test("HEAD with a range gives the 206 headers and no body", async () => {
  const res = await worker.fetch(ask("bytes=0-1", { method: "HEAD" }), { ASSETS: assets() });
  assert.equal(res.status, 206);
  assert.equal(res.headers.get("content-range"), `bytes 0-1/${FILM.length}`);
  assert.equal(res.body, null);
});

test("no range, a missing file, an unreadable range or an encoded body pass through as they are", async () => {
  const plain = await worker.fetch(ask(null), { ASSETS: assets() });
  assert.equal(plain.status, 200);
  assert.equal(Buffer.compare(Buffer.from(await plain.arrayBuffer()), FILM), 0);
  assert.equal((await worker.fetch(ask("bytes=0-1", { path: "/media/none.mp4" }), { ASSETS: assets() })).status, 404);
  for (const range of ["bytes=0-1,5-6", "items=0-1", "bytes=-", "bytes=a-b"]) {
    assert.equal((await worker.fetch(ask(range), { ASSETS: assets() })).status, 200, range);
  }
  assert.equal((await worker.fetch(ask("bytes=0-1"), { ASSETS: assets({ encoding: "gzip" }) })).status, 200);
});
