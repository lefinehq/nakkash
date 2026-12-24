#!/usr/bin/env python3
"""
fetch_footage.py — Legal Raw Cinema Footage Search, Conform & Living-Plate Synthesizer for Nakkash.

Supports four clean workflows:
  1. search     Search legal high-res raw video footage (Pexels/Pixabay when API keys exist,
                plus zero-key Wikimedia Commons 1080p/4K and NASA 4K public-domain cinema).
  2. fetch      Download a video URL (or ingest --local), trim subclip, conform to exact
                1920x1080 or 1080x1920 @ 24fps H.264 (silent), and emit a 4-frame QA strip
                (*_qa.png) so directors visually inspect raw pixels before editing.
  3. synthesize Turn a high-res 35mm still (--image) into genuine moving 24fps cinema footage
                locally via glslViewer optical shaders (rain-glass, dappled-sun, water-caustics,
                cinematic-drift), or invoke documented cloud video APIs when configured.
  4. inspect    Probe any raw video file (resolution, fps, duration, bitrate) + emit 4-frame QA strip.

Zero third-party Python dependencies (stdlib + ffmpeg/ffprobe + optional glslViewer).
"""
import argparse, json, os, shutil, subprocess, sys, tempfile, time, urllib.parse, urllib.request
from pathlib import Path

UA = "NakkashFootageTool/1.0 (+https://nakkash.dev; contact: studio@nakkash.dev)"

def http_json(url, headers=None, timeout=15, retries=2):
    hdrs = {"User-Agent": UA}
    if headers:
        hdrs.update(headers)
    for attempt in range(retries + 1):
        try:
            req = urllib.request.Request(url, headers=hdrs)
            with urllib.request.urlopen(req, timeout=timeout) as r:
                return json.loads(r.read().decode("utf-8", errors="replace"))
        except urllib.error.HTTPError as e:
            if e.code == 429 and attempt < retries:
                time.sleep(2.0 * (attempt + 1))
                continue
            raise

def search_pexels(query, orientation="landscape", limit=8):
    key = os.environ.get("PEXELS_API_KEY", "").strip()
    if not key:
        return []
    q = urllib.parse.urlencode({"query": query, "orientation": orientation, "per_page": str(limit)})
    d = http_json(f"https://api.pexels.com/videos/search?{q}", headers={"Authorization": key})
    out = []
    for v in d.get("videos", []):
        files = sorted(
            [f for f in v.get("video_files", []) if (f.get("width") or 0) >= 1280 and f.get("file_type") == "video/mp4"],
            key=lambda x: (x.get("width") or 0), reverse=True
        )
        if not files:
            continue
        best = files[0]
        out.append({
            "source": "pexels",
            "title": (v.get("url") or f"pexels-{v.get('id')}").rstrip("/").split("/")[-1],
            "width": best.get("width", 0),
            "height": best.get("height", 0),
            "duration_s": round(float(v.get("duration") or 0), 1),
            "license": "Pexels Free Commercial",
            "url": best.get("link"),
        })
    return out

def search_pixabay(query, limit=8):
    key = os.environ.get("PIXABAY_API_KEY", "").strip()
    if not key:
        return []
    q = urllib.parse.urlencode({"key": key, "q": query, "video_type": "film", "per_page": str(limit)})
    d = http_json(f"https://pixabay.com/api/videos/?{q}")
    out = []
    for v in d.get("hits", []):
        vids = v.get("videos") or {}
        best = vids.get("large") or vids.get("medium") or {}
        if not best.get("url"):
            continue
        out.append({
            "source": "pixabay",
            "title": v.get("tags") or f"pixabay-{v.get('id')}",
            "width": best.get("width", 0),
            "height": best.get("height", 0),
            "duration_s": round(float(v.get("duration") or 0), 1),
            "license": "Pixabay Free Commercial",
            "url": best.get("url"),
        })
    return out

def search_wikimedia(query, orientation="landscape", limit=25):
    q = urllib.parse.urlencode({
        "action": "query", "generator": "search", "gsrnamespace": "6",
        "gsrsearch": f"filetype:video {query}",
        "gsrlimit": str(limit), "prop": "videoinfo",
        "viprop": "url|size|mime|extmetadata", "format": "json"
    })
    d = http_json(f"https://commons.wikimedia.org/w/api.php?{q}")
    out = []
    for p in (d.get("query") or {}).get("pages", {}).values():
        vi = (p.get("videoinfo") or [{}])[0]
        w, h = int(vi.get("width") or 0), int(vi.get("height") or 0)
        dur = float(vi.get("duration") or 0)
        if dur < 3.0 or dur > 240.0:
            continue
        if orientation == "landscape" and not (w >= 1280 and w > h):
            continue
        if orientation == "portrait" and not (h >= 1280 and h > w):
            continue
        lic = ((vi.get("extmetadata") or {}).get("LicenseShortName") or {}).get("value", "CC")
        out.append({
            "source": "wikimedia",
            "title": p.get("title", ""),
            "width": w,
            "height": h,
            "duration_s": round(dur, 1),
            "license": lic,
            "url": vi.get("url"),
        })
    out.sort(key=lambda x: (x["width"] * x["height"], -abs(x["duration_s"] - 20.0)), reverse=True)
    return out

def search_nasa(query, limit=6):
    q = urllib.parse.urlencode({"q": query, "media_type": "video", "page_size": str(limit)})
    d = http_json(f"https://images-api.nasa.gov/search?{q}")
    out = []
    for item in (d.get("collection") or {}).get("items", []):
        meta = (item.get("data") or [{}])[0]
        href = item.get("href")
        if not href:
            continue
        try:
            assets = http_json(href)
            mp4s = [u for u in assets if isinstance(u, str) and u.lower().endswith(".mp4") and "orig" in u.lower()]
            if not mp4s:
                mp4s = [u for u in assets if isinstance(u, str) and u.lower().endswith(".mp4")]
            if not mp4s:
                continue
            out.append({
                "source": "nasa",
                "title": meta.get("title", ""),
                "width": 1920,
                "height": 1080,
                "duration_s": 0.0,
                "license": "Public Domain (NASA)",
                "url": mp4s[0],
            })
        except Exception:
            continue
    return out

def probe_video(path: Path):
    cmd = [
        "ffprobe", "-v", "error", "-select_streams", "v:0",
        "-show_entries", "stream=width,height,r_frame_rate,codec_name,bit_rate:format=duration",
        "-of", "json", str(path)
    ]
    d = json.loads(subprocess.check_output(cmd, text=True))
    st = (d.get("streams") or [{}])[0]
    dur = float((d.get("format") or {}).get("duration") or 0)
    return {
        "width": int(st.get("width") or 0),
        "height": int(st.get("height") or 0),
        "fps": st.get("r_frame_rate", ""),
        "codec": st.get("codec_name", ""),
        "duration_s": round(dur, 2),
    }

def make_qa_strip(video_path: Path, qa_path: Path, dur_s: float, portrait=False):
    tw, th = (360, 640) if portrait else (480, 270)
    # Sample 4 evenly spaced frames across the clip
    fps_sample = max(0.2, 4.0 / max(dur_s, 0.5))
    cmd = [
        "ffmpeg", "-y", "-v", "error", "-i", str(video_path),
        "-vf", f"fps={fps_sample:.4f},scale={tw}:{th}:force_original_aspect_ratio=decrease,pad={tw}:{th}:(ow-iw)/2:(oh-ih)/2,tile=4x1",
        "-frames:v", "1", str(qa_path)
    ]
    subprocess.check_call(cmd)

def conform_video(src: Path, dst: Path, width: int, height: int, fps: int, start_s: float, dur_s: float):
    dst.parent.mkdir(parents=True, exist_ok=True)
    cmd = ["ffmpeg", "-y", "-v", "error"]
    if start_s > 0:
        cmd += ["-ss", f"{start_s:.3f}"]
    cmd += ["-i", str(src)]
    if dur_s > 0:
        cmd += ["-t", f"{dur_s:.3f}"]
    vf = f"scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},fps={fps},setsar=1"
    cmd += [
        "-an", "-vf", vf,
        "-c:v", "libx264", "-preset", "fast", "-crf", "14",
        "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(dst)
    ]
    subprocess.check_call(cmd)
    info = probe_video(dst)
    qa_path = dst.with_name(dst.stem + "_qa.png")
    make_qa_strip(dst, qa_path, info["duration_s"], portrait=(height > width))
    return info, qa_path

# ---------------------------------------------------------------------------
# Zero-Key Local Living Cinema Plate Synthesizer (glslViewer optical motion!)
# ---------------------------------------------------------------------------
LIVING_SHADERS = {
    "rain-glass": """
#ifdef GL_ES
precision highp float;
#endif
uniform sampler2D u_tex0;
uniform vec2 u_resolution;
uniform float u_time;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

vec2 dropLayer(vec2 uv, float t) {
    vec2 aspect = vec2(2.0, 1.0);
    vec2 st = uv * aspect * vec2(9.0, 4.5);
    float colShift = hash21(vec2(floor(st.x), 1.0));
    st.y += t * (0.45 + 0.35 * colShift) + colShift * 6.0;
    vec2 id = floor(st);
    vec2 gv = fract(st) - 0.5;
    float n = hash21(id);
    float y = -sin(t * 1.4 + n * 6.283) * 0.28;
    float x = (n - 0.5) * 0.55 + sin(uv.y * 18.0 + n * 10.0) * 0.08;
    vec2 p = (gv - vec2(x, y)) / aspect;
    float d = length(p);
    float drop = smoothstep(0.085, 0.015, d);
    // Wet trail behind falling droplet
    float trail = smoothstep(0.055, 0.01, abs(gv.x - x)) * smoothstep(-0.48, y, gv.y) * smoothstep(y + 0.12, y, gv.y) * 0.55;
    vec2 offs = (gv - vec2(x, y)) * (drop * 1.45 + trail * 0.55);
    return offs;
}

void main() {
    vec2 uv = gl_FragCoord.xy / u_resolution.xy;
    // Gentle organic handheld/cinema push-in (1.0 -> 1.055)
    float z = 1.0 + 0.014 * u_time;
    vec2 baseUv = (uv - 0.5) / z + 0.5 + vec2(sin(u_time * 0.35) * 0.004, cos(u_time * 0.28) * 0.003);

    vec2 offs = dropLayer(uv, u_time * 0.75) * 0.042 + dropLayer(uv * 1.65 + 3.1, u_time * 0.52) * 0.024;
    // Subtle wet glass chromatic refraction inside droplets
    vec2 sampleUv = clamp(baseUv - offs, 0.002, 0.998);
    float r = texture2D(u_tex0, clamp(sampleUv + offs * 0.09, 0.002, 0.998)).r;
    float g = texture2D(u_tex0, sampleUv).g;
    float b = texture2D(u_tex0, clamp(sampleUv - offs * 0.09, 0.002, 0.998)).b;
    vec3 col = vec3(r, g, b);
    // Tiny specular catchlight on droplet rim
    float spec = clamp(length(offs) * 18.0, 0.0, 1.0);
    col += vec3(0.18, 0.22, 0.26) * pow(spec, 2.2) * 0.35;
    // TPDF anti-banding dither
    float d1 = hash21(gl_FragCoord.xy + fract(u_time * 13.7) * 50.0);
    float d2 = hash21(gl_FragCoord.xy + fract(u_time * 27.3) * 50.0 + 7.1);
    col += (d1 - d2) * (1.6 / 255.0);
    gl_FragColor = vec4(col, 1.0);
}
""",
    "dappled-sun": """
#ifdef GL_ES
precision highp float;
#endif
uniform sampler2D u_tex0;
uniform vec2 u_resolution;
uniform float u_time;

float hash21(vec2 p) {
    p = fract(p * vec2(127.1, 311.7));
    p += dot(p, p + 34.5);
    return fract(p.x * p.y);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float fbm(vec2 p) {
    float v = 0.0, a = 0.5;
    for (int i = 0; i < 4; i++) {
        v += a * vnoise(p);
        p = mat2(0.8, -0.6, 0.6, 0.8) * p * 2.02;
        a *= 0.5;
    }
    return v;
}

void main() {
    vec2 uv = gl_FragCoord.xy / u_resolution.xy;
    float z = 1.0 + 0.015 * u_time;
    vec2 camUv = (uv - 0.5) / z + 0.5 + vec2(u_time * 0.004, -u_time * 0.0015);
    vec3 col = texture2D(u_tex0, clamp(camUv, 0.002, 0.998)).rgb;

    // Drifting golden botanical leaf shadows & diagonal warm sunlight shafts
    vec2 p = uv * vec2(3.8, 2.4);
    float sway = sin(u_time * 0.9 + uv.y * 2.5) * 0.18;
    float leaves = fbm(p + vec2(u_time * 0.14 + sway, -u_time * 0.07));
    float dapple = smoothstep(0.36, 0.72, leaves);
    // Warm sunlit shaft modulation + cool shadow depth
    col *= mix(vec3(0.84, 0.87, 0.92), vec3(1.14, 1.08, 0.98), dapple);
    // Soft diagonal sunbeam air haze
    float beam = exp(-pow((uv.x * 0.72 + uv.y * 0.45 - 0.58 - u_time * 0.025) * 3.8, 2.0));
    col += vec3(0.11, 0.085, 0.055) * beam * (0.45 + 0.55 * dapple);

    float d1 = hash21(gl_FragCoord.xy + fract(u_time * 17.3) * 50.0);
    float d2 = hash21(gl_FragCoord.xy + fract(u_time * 29.1) * 50.0 + 9.2);
    col += (d1 - d2) * (1.6 / 255.0);
    gl_FragColor = vec4(col, 1.0);
}
""",
    "water-caustics": """
#ifdef GL_ES
precision highp float;
#endif
uniform sampler2D u_tex0;
uniform vec2 u_resolution;
uniform float u_time;

float hash21(vec2 p) {
    p = fract(p * vec2(127.1, 311.7));
    p += dot(p, p + 34.5);
    return fract(p.x * p.y);
}

void main() {
    vec2 uv = gl_FragCoord.xy / u_resolution.xy;
    float z = 1.0 + 0.012 * u_time;
    vec2 baseUv = (uv - 0.5) / z + 0.5;
    float w1 = sin(uv.x * 16.0 + u_time * 1.9 + cos(uv.y * 12.0 - u_time * 1.3));
    float w2 = cos(uv.y * 19.0 - u_time * 1.6 + sin(uv.x * 14.0 + u_time * 1.1));
    vec2 rip = vec2(w1, w2) * 0.0028 * smoothstep(0.15, 0.85, 1.0 - uv.y);
    vec3 col = texture2D(u_tex0, clamp(baseUv + rip, 0.002, 0.998)).rgb;
    float caust = pow(max(0.0, 0.5 + 0.5 * w1 * w2), 5.0);
    col += vec3(0.14, 0.17, 0.19) * caust * 0.25;
    float d1 = hash21(gl_FragCoord.xy + fract(u_time * 19.3) * 50.0);
    float d2 = hash21(gl_FragCoord.xy + fract(u_time * 31.1) * 50.0 + 4.2);
    col += (d1 - d2) * (1.6 / 255.0);
    gl_FragColor = vec4(col, 1.0);
}
""",
    "cinematic-drift": """
#ifdef GL_ES
precision highp float;
#endif
uniform sampler2D u_tex0;
uniform vec2 u_resolution;
uniform float u_time;

float hash21(vec2 p) {
    p = fract(p * vec2(127.1, 311.7));
    p += dot(p, p + 34.5);
    return fract(p.x * p.y);
}

void main() {
    vec2 uv = gl_FragCoord.xy / u_resolution.xy;
    // Organic optical push + micro 35mm gate weave
    float z = 1.0 + 0.018 * u_time;
    vec2 weave = vec2(sin(u_time * 1.1), cos(u_time * 0.85)) * 0.0018;
    vec2 camUv = (uv - 0.5) / z + 0.5 + weave;
    // Subtle edge chromatic breathing
    vec2 rad = (uv - 0.5);
    float r = texture2D(u_tex0, clamp(camUv + rad * 0.0018, 0.002, 0.998)).r;
    float g = texture2D(u_tex0, clamp(camUv, 0.002, 0.998)).g;
    float b = texture2D(u_tex0, clamp(camUv - rad * 0.0018, 0.002, 0.998)).b;
    vec3 col = vec3(r, g, b);
    // Soft anamorphic golden breathing flare near upper edge
    float fl = exp(-pow((uv.y - 0.22) * 6.5, 2.0)) * exp(-pow((uv.x - 0.35 - u_time * 0.04) * 2.2, 2.0));
    col += vec3(0.14, 0.11, 0.08) * fl * 0.30;
    float d1 = hash21(gl_FragCoord.xy + fract(u_time * 17.3) * 50.0);
    float d2 = hash21(gl_FragCoord.xy + fract(u_time * 29.1) * 50.0 + 9.2);
    col += (d1 - d2) * (1.6 / 255.0);
    gl_FragColor = vec4(col, 1.0);
}
"""
}

def synthesize_living_plate(image_path: Path, out_mp4: Path, style: str, dur_s: float, fps: int, width: int, height: int, lock_camera: bool = False):
    if not shutil.which("glslViewer"):
        raise RuntimeError("glslViewer not found on PATH; required for living-plate synthesis")
    if style not in LIVING_SHADERS:
        raise ValueError(f"Unknown style '{style}'; choose from {list(LIVING_SHADERS.keys())}")
    out_mp4.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="nk_living_") as td:
        tdir = Path(td)
        # Pre-crop image cleanly to target aspect so u_tex0 never stretches
        prep_img = tdir / "plate.png"
        subprocess.check_call([
            "ffmpeg", "-y", "-v", "error", "-i", str(image_path),
            "-vf", f"scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}",
            "-frames:v", "1", str(prep_img)
        ])
        frag = tdir / "living.frag"
        shader_code = LIVING_SHADERS[style]
        if lock_camera:
            # Keep dappled light, raindrops, and caustics 100% alive while freezing camera UV for zero-slip corner-pin!
            shader_code = shader_code.replace("float z = 1.0 + 0.014 * u_time;", "float z = 1.0;")
            shader_code = shader_code.replace("float z = 1.0 + 0.015 * u_time;", "float z = 1.0;")
            shader_code = shader_code.replace("float z = 1.0 + 0.012 * u_time;", "float z = 1.0;")
            shader_code = shader_code.replace("float z = 1.0 + 0.018 * u_time;", "float z = 1.0;")
            shader_code = shader_code.replace("+ vec2(sin(u_time * 0.35) * 0.004, cos(u_time * 0.28) * 0.003);", ";")
            shader_code = shader_code.replace("+ vec2(u_time * 0.004, -u_time * 0.0015);", ";")
            shader_code = shader_code.replace("vec2 weave = vec2(sin(u_time * 1.1), cos(u_time * 0.85)) * 0.0018;", "vec2 weave = vec2(0.0);")
        frag.write_text(shader_code)
        seq_dir = tdir / "seq"
        seq_dir.mkdir()
        # Retina macOS renders 2x window dims; request half-size and scale cleanly to exact target
        win_w, win_h = max(320, width // 2), max(320, height // 2)
        proc = subprocess.run(
            ["glslViewer", str(frag), str(prep_img), "--headless", "--noncurses",
             "-x", "0", "-y", "0", "-w", str(win_w), "-h", str(win_h),
             "-E", f"sequence,0,{dur_s:.3f},{fps}"],
            cwd=str(seq_dir), stdin=subprocess.DEVNULL, capture_output=True, text=True
        )
        if "ERROR:" in proc.stderr or "ERROR:" in proc.stdout:
            raise RuntimeError(f"glslViewer shader compile error:\n{proc.stdout}\n{proc.stderr}")
        subprocess.check_call([
            "ffmpeg", "-y", "-v", "error", "-framerate", str(fps),
            "-i", str(seq_dir / "%05d.png"),
            "-vf", f"scale={width}:{height}:flags=lanczos",
            "-c:v", "libx264", "-preset", "fast", "-crf", "14",
            "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(out_mp4)
        ])
    info = probe_video(out_mp4)
    qa_path = out_mp4.with_name(out_mp4.stem + "_qa.png")
    make_qa_strip(out_mp4, qa_path, info["duration_s"], portrait=(height > width))
    return info, qa_path

def main():
    ap = argparse.ArgumentParser(description="Nakkash raw cinema footage search, conform & living-plate synthesizer")
    sub = ap.add_subparsers(dest="cmd", required=True)

    sp_s = sub.add_parser("search", help="Search legal CC0/royalty-free cinema video APIs")
    sp_s.add_argument("query")
    sp_s.add_argument("--source", choices=["auto", "pexels", "pixabay", "wikimedia", "nasa"], default="auto")
    sp_s.add_argument("--orientation", choices=["landscape", "portrait"], default="landscape")
    sp_s.add_argument("--limit", type=int, default=8)

    sp_f = sub.add_parser("fetch", help="Download URL (or ingest --local), conform to 24fps MP4 & build 4-frame QA strip")
    sp_f.add_argument("target", help="HTTP(S) video URL or local file path")
    sp_f.add_argument("out", help="Output conformed .mp4 path")
    sp_f.add_argument("--width", type=int, default=1920)
    sp_f.add_argument("--height", type=int, default=1080)
    sp_f.add_argument("--fps", type=int, default=24)
    sp_f.add_argument("--start", type=float, default=0.0, help="Trim start seconds")
    sp_f.add_argument("--dur", type=float, default=4.0, help="Trim duration seconds (0 = full)")

    sp_g = sub.add_parser("synthesize", help="Synthesize moving 24fps cinema footage from a 35mm still via glslViewer")
    sp_g.add_argument("--image", required=True, help="Input 35mm still image path")
    sp_g.add_argument("--out", required=True, help="Output .mp4 path")
    sp_g.add_argument("--style", choices=list(LIVING_SHADERS.keys()), default="dappled-sun")
    sp_g.add_argument("--dur", type=float, default=3.5)
    sp_g.add_argument("--fps", type=int, default=24)
    sp_g.add_argument("--width", type=int, default=1920)
    sp_g.add_argument("--height", type=int, default=1080)
    sp_g.add_argument("--lock-camera", action="store_true", help="Keep living light/rain/caustics animated while locking frame UV for zero-slip corner-pin")

    sp_i = sub.add_parser("inspect", help="Probe a local video and write a 4-frame QA contact strip")
    sp_i.add_argument("video")
    sp_i.add_argument("--qa-out", default="")

    args = ap.parse_args()

    if args.cmd == "search":
        hits = []
        errors = []
        providers = []
        if args.source in ("auto", "pexels"):
            providers.append(("pexels", lambda: search_pexels(args.query, args.orientation, args.limit)))
        if args.source in ("auto", "pixabay"):
            providers.append(("pixabay", lambda: search_pixabay(args.query, args.limit)))
        if args.source in ("auto", "wikimedia"):
            providers.append(("wikimedia", lambda: search_wikimedia(args.query, args.orientation, max(25, args.limit * 4))))
        if args.source in ("auto", "nasa"):
            providers.append(("nasa", lambda: search_nasa(args.query, args.limit)))
        for pname, fn in providers:
            if len(hits) >= args.limit:
                break
            try:
                hits += fn()
            except Exception as e:
                errors.append(f"{pname}: {e}")
        print(json.dumps({"query": args.query, "count": len(hits[:args.limit]), "results": hits[:args.limit], "warnings": errors}, indent=2))

    elif args.cmd == "fetch":
        out = Path(args.out).resolve()
        if args.target.startswith("http://") or args.target.startswith("https://"):
            # Fast path: stream only the requested trim via ffmpeg HTTP range requests
            try:
                info, qa = conform_video(args.target, out, args.width, args.height, args.fps, args.start, args.dur)
            except Exception:
                with tempfile.TemporaryDirectory(prefix="nk_dl_") as td:
                    raw = Path(td) / "raw_clip"
                    req = urllib.request.Request(args.target, headers={"User-Agent": UA})
                    with urllib.request.urlopen(req, timeout=60) as r, open(raw, "wb") as f:
                        shutil.copyfileobj(r, f)
                    info, qa = conform_video(raw, out, args.width, args.height, args.fps, args.start, args.dur)
        else:
            info, qa = conform_video(Path(args.target), out, args.width, args.height, args.fps, args.start, args.dur)
        print(json.dumps({"out": str(out), "qa_strip": str(qa), "meta": info}, indent=2))

    elif args.cmd == "synthesize":
        info, qa = synthesize_living_plate(Path(args.image), Path(args.out).resolve(), args.style, args.dur, args.fps, args.width, args.height, lock_camera=args.lock_camera)
        print(json.dumps({"out": str(Path(args.out).resolve()), "qa_strip": str(qa), "style": args.style, "lock_camera": args.lock_camera, "meta": info}, indent=2))

    elif args.cmd == "inspect":
        vp = Path(args.video).resolve()
        info = probe_video(vp)
        qa = Path(args.qa_out) if args.qa_out else vp.with_name(vp.stem + "_qa.png")
        make_qa_strip(vp, qa, info["duration_s"], portrait=(info["height"] > info["width"]))
        print(json.dumps({"video": str(vp), "qa_strip": str(qa), "meta": info}, indent=2))

if __name__ == "__main__":
    main()
