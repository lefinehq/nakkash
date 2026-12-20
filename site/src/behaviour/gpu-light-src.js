// The live lights' shaders (behaviour/gpu-light.js): the Lué asset round's light fields, ported from their numpy sources line
// by line (reports/nakkash-landing/lue-assets/src: t2c_hero.py, t2d_light.py, t2e_light.py, t2b_fields.py `beam`, t2b_post.py
// `finish`), so the canvas draws what the renders drew, live, at the element's real width and corner.
//
// One source, two languages. The shared code is written in a small GLSL subset and translated to WGSL by `wgsl()` below:
// declarations are `float a = …;` (one per statement), functions `float f(float a, vec2 b) {`, no ternaries, no `mod`, no
// reassigned parameters, float literals always with a point, `atan2` for the two-argument arctangent. Each language adds its
// own entry points and the two texture taps (`tap`, `p1`).
//
// Three passes per light and frame, all from the same field function:
//   pre    a 256 x 4 strip of 1-D integrals of the light's bright part (the soft-knee luminance over 1, as finish() takes it):
//          for an edge light the integral up each column above the edge; for the end the band round the horizon's crown per
//          column, the beam per row (and its second moment), and the streak's hot part per column
//   blur   those integrals blurred with finish()'s Gaussians (24 .. 340 px at 2880 wide, the haze's 220, the streak's three)
//   final  the field itself, plus its bloom rebuilt as line sources from the blurred integrals (a Gaussian across the edge or
//          the beam), the hero's crepuscular rays, the haze, then finish()'s tone curve, fades, sRGB and dither
// Measured against the renders in reports/nakkash-landing/lue-assets/gpu (parity.json, sheet.png).
//
// Uniforms: U[0..19], see gpu-light.js `fill()` for what each holds.

export const NU = 24; // vec4 uniforms
export const NP = 256; // integral strip width

const SHARED = /* glsl */ `
const vec3 WHITE = vec3(0.86, 0.93, 1.0);
const vec3 ICE = vec3(0.40, 0.80, 1.12);
const vec3 BLUE = vec3(0.031, 0.238, 0.817);
const vec3 DEEP = vec3(0.011, 0.081, 0.385);
const vec3 INDIGO = vec3(0.020, 0.050, 0.330);
const vec3 CYANICE = vec3(0.30, 0.85, 1.10);
const vec3 ICESOFT = vec3(0.62, 0.86, 1.0);
const vec3 LW = vec3(0.2126, 0.7152, 0.0722);
const float TAU = 6.2831853;
const float NK = 2.8;
const float NSD = 0.24;
const float NSD2 = 0.27;

float lum(vec3 c) { return dot(c, LW); }
float ss(float e0, float e1, float x) { float k = clamp((x - e0) / (e1 - e0), 0.0, 1.0); return k * k * (3.0 - 2.0 * k); }
float gs(float x, float w) { float k = x / w; return exp(-k * k); }
float gn(float x, float s) { float k = x / s; return exp(-0.5 * k * k) / (s * 2.5066283); }
float soft(float y) { float b = 0.0; if (y > 1.0) { b = y - (1.0 - exp(-(y - 1.0))); } return b; }
float ridge(float n, float w, float p) { return pow(1.0 - min(abs(n) / w, 1.0), p); }
float h12(vec2 p) { vec3 q = fract(vec3(p.x, p.y, p.x) * 0.1031); q = q + dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }

float pn(vec2 p, float py) {
  vec2 i = floor(p);
  vec2 f = p - i;
  vec2 w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  float i0 = i.y;
  float i1 = i.y + 1.0;
  if (py > 0.0) { i0 = i0 - py * floor(i0 / py); i1 = i1 - py * floor(i1 / py); }
  float a = TAU * h12(vec2(i.x, i0));
  float b = TAU * h12(vec2(i.x + 1.0, i0));
  float c = TAU * h12(vec2(i.x, i1));
  float d = TAU * h12(vec2(i.x + 1.0, i1));
  float va = cos(a) * f.x + sin(a) * f.y;
  float vb = cos(b) * (f.x - 1.0) + sin(b) * f.y;
  float vc = cos(c) * f.x + sin(c) * (f.y - 1.0);
  float vd = cos(d) * (f.x - 1.0) + sin(d) * (f.y - 1.0);
  return mix(mix(va, vb, w.x), mix(vc, vd, w.x), w.y);
}
float nev(vec2 p, float t, float sd) {
  float a = pn(p + vec2(sd * 17.31 + 3.7, sd * 5.71 + 1.3), 0.0);
  float b = pn(p + vec2(sd * 9.13 + 101.7, sd * 3.17 + 57.3), 0.0);
  return (cos(TAU * t) * a + sin(TAU * t) * b) / NSD;
}
float nev2(vec2 p, float t, float sd) {
  float a = pn(p + vec2(sd * 17.31 + 3.7, sd * 5.71 + 1.3), 0.0) + 0.5 * pn(p * 2.0 + vec2(sd * 7.7 + 31.1, 11.9), 0.0);
  float b = pn(p + vec2(sd * 9.13 + 101.7, sd * 3.17 + 57.3), 0.0) + 0.5 * pn(p * 2.0 + vec2(sd * 2.9 + 71.3, 41.5), 0.0);
  return (cos(TAU * t) * a + sin(TAU * t) * b) / NSD2;
}

float sdEl(float X, float Y) {
  float ew = U[2].x;
  float r = U[2].y;
  float qx = abs(X - 0.5 * ew) - (0.5 * ew - r);
  float qy = r - Y;
  return length(max(vec2(qx, qy), vec2(0.0))) + min(max(qx, qy), 0.0) - r;
}

vec3 tone(vec3 acc0, float expo, float white, float whiten, float hot0) {
  vec3 a = max(acc0 * expo, vec3(0.0));
  vec3 pc = 1.0 - exp(-a);
  float Y = lum(a);
  float Yt = Y * (1.0 + Y / (white * white)) / (1.0 + Y);
  vec3 c = a * (Yt / max(Y, 0.0000001));
  float Yc = min(Yt, 1.0);
  float m = max(c.r, max(c.g, c.b));
  float k = 1.0;
  if (m > 1.0) { k = clamp((1.0 - Yc) / max(m - Yc, 0.000001), 0.0, 1.0); }
  c = Yc + (c - Yc) * k;
  c = 0.4 * c + 0.6 * pc;
  float Y2 = lum(c);
  float hot = pow(clamp((Y2 - hot0) / (1.0 - hot0), 0.0, 1.0), 1.5) * whiten;
  return clamp(c * (1.0 - hot) + Y2 * hot, vec3(0.0), vec3(1.0));
}
vec3 srgb(vec3 c) {
  vec3 lo = 12.92 * c;
  vec3 hi = 1.055 * pow(c, vec3(0.41666667)) - 0.055;
  return mix(lo, hi, step(vec3(0.0031308), c));
}
vec3 finishPx(vec3 c0, vec2 fc, float yfrac) {
  vec3 c = c0;
  float xf = (fc.x - 0.5) / max(U[0].x - 1.0, 1.0);
  float e = U[5].y;
  float f = clamp(min(xf, 1.0 - xf) / e, 0.0, 1.0);
  c = c * (f * f * (3.0 - 2.0 * f));
  float tt = clamp(yfrac / U[5].x, 0.0, 1.0);
  c = c * (tt * tt * (3.0 - 2.0 * tt));
  return srgb(c);
}
vec3 dither(vec3 s, vec2 fc) {
  float k = U[21].z;
  float n = h12(fc + vec2(k * 7.13, k * 3.71)) - h12(fc * 1.37 + vec2(k * 1.9 + 3.3, k * 5.3 + 9.1));
  return s + vec3(n * 1.25 / 255.0);
}

// The Loop's pillar (t2d_light.pillar): a hollow limb-bright tube on the edge, filaments at three scales (fine and mid change in
// place, coarse drifts up), a pool on the edge, and a blue haze round it. X, Y in design px, the edge at Y = 0.
vec3 pillar(float X, float Y, float t, float cx, float hw, float ht, float S, float sd) {
  float u = (X - cx) / hw;
  float au = abs(u);
  float hp = -Y / ht;
  vec3 L = vec3(0.0);
  if (hp <= 0.0 || au > 3.2) { return L; }
  float ins = ss(1.02, 0.94, au);
  float along = exp(-hp / 0.30) * ss(1.0, 0.7, hp);
  if (au < 1.1) {
    float tube = ins * (0.30 + 0.70 * pow(au, 5.0));
    float a1 = (au - 0.985) * hw / (1.3 * S);
    float a2 = (au - 0.975) * hw / (9.0 * S);
    float a3 = (au - 0.985) * hw / (0.9 * S);
    float lips = exp(-a1 * a1) + 0.35 * exp(-a2 * a2);
    float fil = 0.0;
    if (ins > 0.0 && hp < 1.0) {
      float n0 = nev(vec2(X / (1.4 * S * NK), Y / (170.0 * S * NK)), t, sd + 1.0);
      float n1 = nev(vec2(X / (3.2 * S * NK), Y / (260.0 * S * NK)), t, sd + 2.0);
      float cy = 420.0 * S * NK;
      float off = fract(U[0].w / 8.0 * (U[2].w / cy) / 32.0) * 32.0;
      float n2 = pn(vec2(X / (8.0 * S * NK) + sd * 13.7, Y / cy + off), 32.0) / NSD;
      fil = 0.6 * ridge(n0, 0.28, 2.0) * exp(-hp / 0.20) + 0.85 * ridge(n1, 0.34, 2.0) * exp(-hp / 0.30) + 0.5 * ridge(n2, 0.45, 2.0) * exp(-hp / 0.48);
      fil = fil * ins;
    }
    float pool = exp(-hp / 0.035) * ins;
    float b = (0.5 * tube + 1.1 * fil) * along + 0.9 * pool;
    float m = ss(0.0, 0.85, hp);
    vec3 col = (1.0 - m) * (0.6 * ICE + 0.4 * WHITE) + m * BLUE;
    L = b * col * 2.4 + lips * exp(-hp / 0.42) * ss(1.0, 0.75, hp) * ICESOFT * 3.2 + exp(-a3 * a3) * 0.05 * ss(0.3, 0.6, hp) * ss(1.0, 0.8, hp) * ICE;
  }
  float hz = gs(u, 1.15) * exp(-hp / 0.45);
  float nz = nev(vec2(X / (88.0 * S * NK), Y / (160.0 * S * NK)), t, sd + 3.0);
  return L + hz * (1.0 + 0.25 * nz) * (0.6 * BLUE + 0.4 * DEEP) * 0.4;
}
`;

// ---- the fields. Each returns linear light at design coordinates: X from the element's left edge, Y down from its top edge.

const HERO = /* glsl */ `
float arc(float rr, float ang, float Y, float R, float pkw, float st, float wd, float ph, float t) {
  float k = (rr - R) / wd;
  float sway = 0.22 * sin(TAU * t + ph);
  float a = (ang - 1.5707963 - sway) / 0.55;
  float h = clamp(-Y / pkw, 0.0, 1.0);
  return exp(-k * k) * exp(-a * a) * ss(0.0, 0.25, h) * st;
}
// t2c_hero.field: the editor is the eclipsing body; a lip on its top edge, a corona, three orbit arcs centred behind it
vec3 field(float X, float Y) {
  vec3 L = vec3(0.0);
  float d = sdEl(X, Y);
  if (d <= 0.001) { return L; }
  float ew = U[2].x;
  float t = U[0].z;
  float kf = U[4].x;
  float cx = 0.5 * ew;
  float u = (X - cx) / cx;
  float sidefade = exp(-max(Y, 0.0) / 40.0);
  float u0 = 0.55 * sin(TAU * t);
  float lobe = (0.14 + 0.86 * gs(u, 0.62)) * (1.0 + 0.04 * cos(TAU * t));
  float hot = gs(u - u0, 0.10);
  float lip = exp(-d / 0.9) * (lobe + 1.6 * hot) * sidefade;
  float cor = exp(-d / (14.0 * kf)) * (lobe + 0.9 * hot) * sidefade;
  float body = exp(-d / (70.0 * kf)) * (lobe + 0.4 * hot);
  float tail = exp(-d / (260.0 * kf)) * (0.6 + 0.4 * lobe);
  L = lip * 7.0 * (0.5 * WHITE + 0.5 * ICESOFT) + cor * 2.2 * ICE + body * 0.55 * BLUE + tail * 0.10 * DEEP;
  float c0 = 0.2 * ew;
  float rr = length(vec2(X - cx, Y - c0));
  float ang = atan2(c0 - Y, X - cx);
  L = L + arc(rr, ang, Y, c0 + U[3].x * ew, U[3].x * ew, 1.1, 0.7, 0.0, t) * ICE;
  L = L + arc(rr, ang, Y, c0 + U[3].y * ew, U[3].y * ew, 0.75, 0.65, 2.1, t) * (0.5 * ICE + 0.5 * BLUE);
  L = L + arc(rr, ang, Y, c0 + U[3].z * ew, U[3].z * ew, 0.45, 0.6, 4.2, t) * (0.5 * ICE + 0.5 * BLUE);
  return L * ss(0.7 * U[3].w, 0.0, Y);
}
`;

const LOOP = /* glsl */ `
// t2d_light.field, kind loop: the card's top edge is the pillar's foot; lip, corona, a glint swaying along the edge
vec3 field(float X, float Y) {
  vec3 L = vec3(0.0);
  float d = sdEl(X, Y);
  if (d <= 0.001) { return L; }
  float ew = U[2].x;
  float t = U[0].z;
  float kf = U[4].x;
  float cx = 0.5 * ew;
  float u = (X - cx) / cx;
  float sidefade = exp(-max(Y, 0.0) / 40.0);
  float u0 = 0.62 * sin(TAU * t);
  float lobe = (0.22 + 0.78 * gs(u, 0.42)) * (1.0 + 0.04 * cos(TAU * t));
  float hot = gs(u - u0, 0.10);
  float lip = exp(-d / 0.9) * (lobe + 1.6 * hot) * sidefade;
  float cor = exp(-d / (14.0 * kf)) * (lobe + 0.9 * hot) * sidefade;
  float body = exp(-d / (64.0 * kf)) * (lobe + 0.4 * hot);
  float tail = exp(-d / (250.0 * kf)) * (0.6 + 0.4 * lobe);
  L = lip * 5.5 * (0.5 * WHITE + 0.5 * ICESOFT) + cor * 1.5 * ICE + body * 0.36 * BLUE + tail * 0.07 * DEEP;
  L = L + pillar(X, Y, t, cx, 0.5 * U[3].z, U[3].w, U[4].y, 0.0) * (1.0 + 0.06 * sin(TAU * t));
  return L * ss(0.7 * U[3].y, 0.0, Y);
}
`;

const EN1 = /* glsl */ `
// t2e_light.field, take t2e1: per card a short rim on the middle of the top edge, a small dome, the Loop's pillar at card scale;
// the three cards a third of a loop apart
vec3 field(float X, float Y) {
  vec3 L = vec3(0.0);
  float d = sdEl(X, Y);
  if (d <= 0.0 || Y >= 0.5) { return L; }
  float cw = U[2].x;
  float k = U[3].x;
  float ph = U[0].z + k / 3.0;
  float cx = 0.5 * cw;
  float u = (X - cx) / cx;
  float hp = max(-Y, 0.0);
  float prof = gs(u, 0.36);
  float u0 = 0.32 * sin(TAU * ph);
  float hot = gs(u - u0, 0.11) * gs(u, 0.5);
  float br = 1.0 + 0.06 * sin(TAU * ph);
  float lip = exp(-d / 0.8) * (prof + 1.3 * hot);
  float cor = exp(-d / 7.0) * (0.8 * prof + 0.7 * hot);
  float e = length(vec2(u / 0.3, hp / (0.6 * U[3].z)));
  float dome = exp(-1.8 * pow(e, 1.4)) * (1.0 - step(0.0, Y));
  L = lip * 6.0 * br * (0.5 * WHITE + 0.5 * ICESOFT) + cor * 1.6 * ICE + dome * 0.42 * br * (0.55 * BLUE + 0.45 * ICE);
  if (U[3].y < 0.5) { L = L + pillar(X, Y, ph, cx, 46.0, 72.0, 0.3, k * 7.0 + 4.0) * 0.42 * br; }
  return L;
}
`;

const EN2 = /* glsl */ `
// t2e_light.field, take t2e2: a razor rim along every card's top edge round its inner corners, a low glow band whose brightness
// is one lobe across the row (the middle card brightest), and one glint running the row once per loop
vec3 field(float X, float Y) {
  vec3 L = vec3(0.0);
  float d = sdEl(X, Y);
  if (d <= 0.001) { return L; }
  float cw = U[2].x;
  float t = U[0].z;
  float k = U[3].x;
  float pl = U[3].w;
  float pr = U[4].x;
  float cx = 0.5 * cw;
  float u = (X - cx) / cx;
  float hp = max(-Y, 0.0);
  float below = max(Y, 0.0);
  float Ur = 0.62 * u;
  float ends = ss(1.0, 0.72, abs(u));
  float u0 = -1.3 + 2.6 * t;
  float amp = ss(0.0, 0.14, t) * ss(1.0, 0.86, t);
  float hotU = u - u0;
  float bandf = 7.0;
  float hzf = 12.0;
  if (U[3].y < 0.5) {
    Ur = (k - 1.0) * 0.68 + 0.32 * u;
    ends = 1.0;
    if (k < 0.5) { ends = ss(1.0, 0.72, -u); }
    if (k > 1.5) { ends = ss(1.0, 0.72, u); }
    u0 = -1.25 + 2.5 * t;
    amp = ss(0.0, 0.1, t) * ss(1.0, 0.9, t);
    hotU = (Ur - u0) / 0.32;
    bandf = 12.0;
    hzf = 28.0;
  }
  float lobe = (0.34 + 0.66 * gs(Ur, 0.62)) * ends * (1.0 + 0.04 * cos(TAU * t));
  float hot = amp * gs(hotU, 0.16) * ends;
  float down = exp(-below / 7.0) * (1.0 - step(16.5, below));
  float lip = exp(-d / 0.8) * (lobe + 1.5 * hot) * down;
  float cor = exp(-d / 6.0) * (0.8 * lobe + 0.8 * hot) * down;
  float sides = ss(0.0, 24.0, X) * ss(cw, cw - 24.0, X);
  float ab = 1.0 - step(0.0, Y);
  float band = exp(-hp / bandf) * ab * (lobe + 0.5 * hot) * sides;
  float hz = exp(-hp / hzf) * ab * lobe * sides;
  L = lip * 6.0 * (0.5 * WHITE + 0.5 * ICESOFT) + cor * 1.5 * ICE + band * 0.38 * (0.6 * ICE + 0.4 * BLUE) + hz * 0.12 * (0.6 * BLUE + 0.4 * DEEP);
  float f = 1.0;
  if (pl > 0.0) { f = f * ss(-pl, 0.0, X); }
  if (pr > 0.0) { f = f * ss(cw + pr, cw, X); }
  return L * f;
}
`;

const END = /* glsl */ `
// The end: t2b_fields.beam (a cusp of fibres rising from the horizon, razor lips, a white-hot root, a blue flank and haze) over
// the Blender planet's crown, which is static and fitted here (a 6.8 px ICE plateau on the limb, a faint blue shell band above
// it; reports/nakkash-landing/lue-assets/gpu/crown_fit.py, 5 % mean error). X, Y in the render's 1x px (1440 x 550), the
// horizon at Y = 440; the canvas holds the render down to it.
float crownTop(float dx) { return 415.45 + 0.000302 * dx * dx; }
float plat(float dv) { return ss(-0.977, 0.977, dv) * ss(7.79, 5.836, dv); }
vec3 crown(float X, float Y) {
  float dx = X - 720.0;
  float dv = Y - crownTop(dx);
  float A = 22.61 * exp(-pow(abs(dx) / 187.82, 1.941));
  float band = ss(-4.33, -2.376, dv) * ss(0.977, -0.977, dv);
  return A * plat(dv) * vec3(0.534, 1.081, 1.565) + 0.434 * gs(dx, 155.0) * band * vec3(0.173, 1.008, 3.356);
}
vec3 field(float X, float Y) {
  float t = U[0].z;
  float hp = 440.0 - Y;
  vec3 L = vec3(0.0);
  if (hp > 0.0) {
    float hw = 186.0 * exp(-hp / 84.0) + 0.6;
    float dx = X - 720.0;
    float u = dx / hw;
    float au = abs(u);
    float core = pow(max(1.0 - au, 0.0), 1.3) * exp(-hp / 75.0);
    float fibres = 0.0;
    if (au < 1.0) {
      float ins = ss(1.0, 0.9, au);
      float ui = clamp((u * 0.5 + 0.5) * 511.0, 0.0, 511.0);
      float sc = U[0].w / 6.0 * 768.0;
      float c1 = 40.0 * NK;
      float c2 = 90.0 * NK;
      float o1 = fract(sc / c1 / 48.0) * 48.0;
      float o2 = fract(sc / c2 / 48.0) * 48.0;
      vec2 p1c = vec2(ui / (1.6 * NK), 1.8 * hp / c1 + o1);
      vec2 p2c = vec2(ui / (4.0 * NK), 1.2 * hp / c2 + o2);
      float f1 = (pn(p1c, 48.0) + 0.5 * pn(p1c * 2.0 + vec2(17.3, 0.0), 96.0)) / NSD2;
      float f2 = (pn(p2c + vec2(41.0, 0.0), 48.0) + 0.5 * pn(p2c * 2.0 + vec2(83.1, 0.0), 96.0)) / NSD2;
      fibres = (0.8 * ridge(f1, 0.5, 2.4) + 0.5 * ridge(f2, 0.55, 1.8)) * ins * exp(-hp / 165.0);
    }
    float a = (au - 1.0) * hw / 0.625;
    float lips = exp(-a * a) * exp(-hp / 260.0) * ss(390.0, 280.0, hp);
    float b = (au - 1.0) * hw / 4.0;
    float lipglow = exp(-b * b) * exp(-hp / 150.0);
    float hw2 = 325.5 * exp(-hp / 96.6) + 1.5;
    float flank = pow(max(1.0 - abs(dx / hw2), 0.0), 1.6) * exp(-hp / 130.0);
    float rx = dx / 75.0;
    float ry = hp / 6.0;
    float root = exp(-rx * rx - ry * ry);
    float mc = ss(0.0, 0.85, au);
    vec3 corecol = (1.0 - mc) * (0.5 * WHITE + 0.5 * ICE) + mc * ICE;
    L = (core * 2.6 + fibres * pow(core, 0.35) * 2.6 + fibres * 0.6) * corecol + (lips * 3.4 + lipglow * 0.5) * ICESOFT + flank * 1.4 * (0.35 * ICE + 0.65 * BLUE) + root * 3.5 * WHITE;
    float hz = gs(dx, 220.0) * exp(-hp / 150.0);
    float nz = nev(vec2(X / (48.0 * NK), Y / (36.0 * NK)), t, 9.0);
    L = L + hz * (1.0 + 0.18 * nz) * (0.55 * BLUE + 0.45 * DEEP) * 0.3;
    L = L * (1.0 + 0.07 * sin(TAU * t));
  }
  return L + crown(X, Y);
}
`;

// ---- the passes

const EDGE_PASSES = /* glsl */ `
// pre: the bright part's integral up each column, from the edge to the canvas's top (finer near the edge, where the lip is)
vec4 pre(vec2 fc) {
  float X = (fc.x / U[19].y * (U[0].x / U[1].x) - U[1].z) * U[1].y;
  float A = U[19].x;
  float I = 0.0;
  for (int k = 0; k < 64; k++) {
    float s = (float(k) + 0.5) / 64.0;
    float dd = A * s * s * s;
    I = I + soft(lum(field(X, -dd))) * 3.0 * A * s * s / 64.0;
  }
  return vec4(I, 0.0, 0.0, 0.0);
}
float harm(float th, float t) {
  return 0.5 * cos(3.0 * th + 3.92759 + TAU * t) + 0.35 * cos(7.0 * th + 4.87378 - TAU * t) + 0.3 * cos(13.0 * th + 1.886 + TAU * t)
    + 0.22 * cos(29.0 * th + 0.03308 + TAU * t) + 0.16 * cos(61.0 * th + 5.00813 - TAU * t) + 0.1 * cos(127.0 * th + 1.90401 - TAU * t);
}
// t2b_post.rays for the hero, as line sources: the light on the edge, smeared outward from a point behind the editor with an
// exponential decay per step, broken by the same angular harmonics (seed 7) whose phases turn once per loop
vec3 rays(float X, float Y, float Wd) {
  vec3 R = vec3(0.0);
  float ew = U[2].x;
  float cx = 0.5 * ew;
  float cyc = 0.2 * ew;
  if (Y >= 0.0) { return R; }
  float dyc = cyc - Y;
  float f = cyc / dyc;
  float xc = cx + (X - cx) * f;
  if (abs(xc - cx) > 1.02 * cx) { return R; }
  float dist = length(vec2(X - cx, Y - cyc));
  float rc = dist * f;
  float xfc = (xc / U[1].y + U[1].z) / (U[0].x / U[1].x);
  float Ic = tap(vec2(xfc, 1.5 / 10.0)).y;
  float stp = U[4].y;
  float dec = U[20].y;
  float a = harm(atan2(Y - cyc, X - cx), U[0].z) / U[20].x;
  float md = 1.0 - U[20].z * 0.5 * (1.0 + a);
  float v = U[20].w * (1.0 - dec) / stp * Ic * (dist / dyc) * pow(dec, max(dist - rc - 6.0, 0.0) / stp) * pow(md, 1.6);
  float rf = clamp(dist / (0.45 * Wd), 0.0, 1.0);
  return v * ((1.0 - rf) * (0.55 * ICE + 0.45 * WHITE) + rf * BLUE);
}
vec3 shade(vec2 fc) {
  vec2 css = (fc - 0.5) / U[1].x;
  float X = (css.x - U[1].z) * U[1].y;
  float Y = (css.y - U[1].w) * U[1].y;
  float d = sdEl(X, Y);
  if (d <= 0.001) { return vec3(0.0); }
  vec3 L = field(X, Y);
  float sp = U[2].z;
  float Wd = sp * 2880.0;
  vec3 acc = L + soft(lum(L)) * (U[7].x * WHITE + U[7].y * (0.5 * WHITE + 0.5 * CYANICE));
  float xf = css.x / (U[0].x / U[1].x);
  vec4 Ib = tap(vec2(xf, 0.5 / 10.0));
  vec4 Ih = tap(vec2(xf, 1.5 / 10.0));
  float sf = 1.0;
  if (Y > 0.0) { sf = exp(-Y / 40.0); }
  float dd = d - 3.0;
  acc = acc + (U[7].z * Ib.x * gn(dd, 24.0 * sp) * ICE + U[7].w * Ib.y * gn(dd, 60.0 * sp) * (0.35 * ICE + 0.65 * BLUE)
    + U[8].x * Ib.z * gn(dd, 150.0 * sp) * (0.5 * BLUE + 0.5 * INDIGO) + U[8].y * Ib.w * gn(dd, 340.0 * sp) * INDIGO) * sf;
  if (U[6].z > 0.0) {
    float nz = nev(vec2(X / (Wd / 512.0 * 40.0 * NK), Y / (U[2].w / 256.0 * 30.0 * NK)), U[0].z, 3.0);
    acc = acc + U[6].z * Ih.x * gn(dd, 220.0 * sp) * sf * (1.0 + U[21].y * nz) * (0.5 * BLUE + 0.5 * ICE);
  }
  if (U[6].w > 0.0) { acc = acc + U[6].w * rays(X, Y, Wd); }
  vec3 c = tone(acc, U[5].z, U[6].y, U[5].w, U[6].x);
  return dither(finishPx(c, fc, (fc.y - 0.5) / max(U[0].y - 1.0, 1.0)), fc);
}
`;

const END_PASSES = /* glsl */ `
// pre, four rows: 0 the bright part across the crown's band per column (the limb's whole band, below the horizon too); 1 the
// beam above the band per row; 2 its second moment about the axis; 3 the streak's hot part (luminance over 4 in the 74-84 % rows)
// across the band per column
vec4 pre(vec2 fc) {
  int row = int(fc.y);
  float Wc = U[0].x / U[1].x * U[1].y;
  float Hc = U[0].y / U[1].x * U[1].y;
  float v = 0.0;
  if (row == 0 || row == 3) {
    float X = fc.x / 256.0 * Wc;
    // the whole band, also where the limb runs under the horizon (the render's light there still blooms up into the canvas);
    // row 3 only the streak's rows (74-84 % of the render) and only its hot part
    float ya = crownTop(X - 720.0) + 3.4 - 14.0;
    float yb = ya + 26.0;
    if (row == 3) { ya = max(ya, 407.0); yb = min(yb, 462.0); }
    if (ya < yb) {
      for (int k = 0; k < 48; k++) {
        float Y = ya + (float(k) + 0.5) / 48.0 * (yb - ya);
        float l = lum(field(X, Y));
        if (row == 0) { v = v + soft(l); } else { v = v + l * step(4.0, l); }
      }
      v = v * (yb - ya) / 48.0;
    }
  } else {
    // rows 1, 2: the beam above the band per row, and its second moment about the axis
    float Y = fc.x / 256.0 * Hc;
    float hp = 440.0 - Y;
    float Xm = 1.2 * (325.5 * exp(-max(hp, 0.0) / 96.6) + 1.5) + 30.0;
    for (int k = 0; k < 128; k++) {
      float X = 720.0 + (-1.0 + 2.0 * (float(k) + 0.5) / 128.0) * Xm;
      if (Y < crownTop(X - 720.0) + 3.4 - 14.0) {
        float b = soft(lum(field(X, Y)));
        if (row == 1) { v = v + b; } else { v = v + b * (X - 720.0) * (X - 720.0); }
      }
    }
    v = v * 2.0 * Xm / 128.0;
  }
  return vec4(v, 0.0, 0.0, 0.0);
}
vec3 bloomEnd(float dv, float dx, float Ib, float Jb, float Mb, float s) {
  float sw = sqrt(s * s + max(Mb / max(Jb, 0.0001), 0.0));
  return vec3(Ib * gn(dv - 3.0, s) + Jb * gn(dx, sw));
}
vec3 shade(vec2 fc) {
  vec2 css = (fc - 0.5) / U[1].x;
  vec2 bx0 = vec2(U[0].x, U[0].y) / U[1].x;
  if (U[23].x > 0.0 && length(vec2((css.x - 0.5 * bx0.x) / U[23].x, (css.y - bx0.y) / bx0.y)) > 1.0) { return vec3(0.0); }
  float X = css.x * U[1].y;
  float Y = css.y * U[1].y;
  float Hc = U[0].y / U[1].x * U[1].y;
  vec3 L = field(X, Y);
  vec3 acc = L + soft(lum(L)) * (U[7].x * WHITE + U[7].y * (0.5 * WHITE + 0.5 * CYANICE));
  float dx = X - 720.0;
  float dv = Y - crownTop(dx) - 3.4;
  float xf = css.x / (U[0].x / U[1].x);
  float yf = Y / Hc;
  vec4 Ib = tap(vec2(xf, 0.5 / 10.0));
  vec4 Ih = tap(vec2(xf, 1.5 / 10.0));
  vec4 Jb = tap(vec2(yf, 2.5 / 10.0));
  vec4 Jh = tap(vec2(yf, 3.5 / 10.0));
  vec4 Mb = tap(vec2(yf, 4.5 / 10.0));
  vec4 Mh = tap(vec2(yf, 5.5 / 10.0));
  float sp = U[2].z;
  acc = acc + U[7].z * bloomEnd(dv, dx, Ib.x, Jb.x, Mb.x, 24.0 * sp) * ICE;
  acc = acc + U[7].w * bloomEnd(dv, dx, Ib.y, Jb.y, Mb.y, 60.0 * sp) * (0.35 * ICE + 0.65 * BLUE);
  acc = acc + U[8].x * bloomEnd(dv, dx, Ib.z, Jb.z, Mb.z, 150.0 * sp) * (0.5 * BLUE + 0.5 * INDIGO);
  acc = acc + U[8].y * bloomEnd(dv, dx, Ib.w, Jb.w, Mb.w, 340.0 * sp) * INDIGO;
  float nz = nev(vec2(X / (112.5 * NK), Y / (64.5 * NK)), U[0].z, 3.0);
  acc = acc + U[6].z * bloomEnd(dv, dx, Ih.x, Jh.x, Mh.x, 220.0 * sp) * (1.0 + 0.2 * nz) * (0.5 * BLUE + 0.5 * ICE);
  // the streak: finish()'s three anamorphic layers, the crown's hot part spread along its rows (U[22]: the layers' lengths).
  // A row meets the limb's plateau only where crownTop lies within [Y - 7.8, Y + 1], a stretch found in closed form on each
  // side of the axis; 16 points a side sum the streak from there.
  float ya = Y - 7.8 - 415.45;
  float yb = Y + 1.0 - 415.45;
  if (yb > 0.0 && U[6].w > 0.0) {
    float xa = sqrt(max(ya, 0.0) / 0.000302);
    float xb = min(sqrt(yb / 0.000302), 400.0);
    float stp = (xb - xa) / 16.0;
    vec3 st = vec3(0.0);
    if (stp > 0.0) {
      for (int k = 0; k < 16; k++) {
        float xk = xa + (float(k) + 0.5) * stp;
        float w = plat(Y - crownTop(xk)) / 6.81 * stp;
        float Wc = U[0].x / U[1].x * U[1].y;
        float vr = tap(vec2((720.0 + xk) / Wc, 6.5 / 10.0)).x * w;
        float vl = tap(vec2((720.0 - xk) / Wc, 6.5 / 10.0)).x * w;
        st = st + vr * vec3(gn(dx - xk, U[22].x), gn(dx - xk, U[22].y), gn(dx - xk, U[22].z));
        st = st + vl * vec3(gn(dx + xk, U[22].x), gn(dx + xk, U[22].y), gn(dx + xk, U[22].z));
      }
    }
    acc = acc + U[6].w * (0.55 * st.x * WHITE + 0.45 * st.y * (0.6 * ICE + 0.4 * WHITE) + 0.35 * st.z * (0.5 * ICE + 0.5 * BLUE));
  }
  vec3 c = finishPx(tone(acc, U[5].z, U[6].y, U[5].w, U[6].x), fc, Y / 550.0);
  // the button's answer (styles/site.css): the light brightens (brightness 1.22, saturate 1.06) and a lit layer screens over it,
  // a hot core on the horizon, a long thin flare along it and a tall soft glow (the ::after's three gradients, in sRGB)
  float fl = U[8].z;
  if (fl > 0.0) {
    vec3 b = clamp(c * (1.0 + 0.22 * fl), vec3(0.0), vec3(1.0));
    float s = 1.0 + 0.06 * fl;
    vec3 sat = vec3(dot(b, vec3(0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s)),
      dot(b, vec3(0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s)),
      dot(b, vec3(0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s)));
    vec2 bx = vec2(U[0].x, U[0].y) / U[1].x;
    vec2 p = css - vec2(0.5 * bx.x, bx.y);
    float g1 = length(p / (bx * vec2(0.22, 0.07)));
    float g2 = length(p / (bx * vec2(0.48, 0.03)));
    float g3 = length(p / (bx * vec2(0.14, 0.60)));
    vec4 c1 = vec4(vec3(0.604, 0.8529, 1.0) * 0.22, 0.22);
    vec4 l1 = mix(c1, vec4(0.0), clamp(g1 * 2.0 - 1.0, 0.0, 1.0));
    if (g1 < 0.5) { l1 = mix(vec4(0.4), c1, g1 * 2.0); }
    vec4 l2 = vec4(vec3(0.695, 0.9033, 1.0) * 0.45, 0.45) * max(1.0 - g2, 0.0);
    vec4 l3 = vec4(vec3(0.4971, 0.7732, 1.0) * 0.16, 0.16) * max(1.0 - g3, 0.0);
    vec4 lay = l2 + l3 * (1.0 - l2.a);
    lay = l1 + lay * (1.0 - l1.a);
    vec3 cp = lay.rgb * fl;
    c = mix(c, sat, fl) + cp * (1.0 - mix(c, sat, fl));
  }
  return dither(c, fc);
}
`;

const BLUR = /* glsl */ `
// blur: the integrals blurred with finish()'s Gaussians; a channel whose sigma is negative passes the raw integral
vec4 blurPass(vec2 fc) {
  int j = int(fc.x);
  int r2 = int(fc.y);
  int r1 = r2 / 2;
  vec4 sg = U[9 + r2];
  vec4 s = max(sg, vec4(0.3));
  vec4 acc = vec4(0.0);
  for (int k = 0; k < 256; k++) {
    vec4 z = vec4(float(j - k)) / s;
    acc = acc + p1(k, r1) * exp(-0.5 * z * z);
  }
  acc = acc / (s * 2.5066283);
  float raw = p1(j, r1);
  if (sg.x < 0.0) { acc.x = raw; }
  if (sg.y < 0.0) { acc.y = raw; }
  if (sg.z < 0.0) { acc.z = raw; }
  if (sg.w < 0.0) { acc.w = raw; }
  return acc;
}
`;

const KIND = { hero: HERO, loop: LOOP, en1: EN1, en2: EN2, end: END };

/** The shared GLSL subset to WGSL (see the head of this file for what the subset allows). */
export function wgsl(src) {
  const T = { float: 'f32', vec2: 'vec2f', vec3: 'vec3f', vec4: 'vec4f', int: 'i32', bool: 'bool' };
  return src
    .replace(/\b(float|vec2|vec3|vec4|int|bool)\s+(\w+)\s*\(([^)]*)\)\s*\{/g, (_, r, n, ps) =>
      `fn ${n}(${ps.split(',').map((p) => p.trim()).filter(Boolean).map((p) => { const [t, v] = p.split(/\s+/); return `${v}: ${T[t]}`; }).join(', ')}) -> ${T[r]} {`)
    .replace(/\bconst\s+(?:float|vec2|vec3|vec4|int)\s+(\w+)\s*=/g, 'const $1 =')
    .replace(/for\s*\(\s*int\s+/g, 'for (var ')
    .replace(/\b(?:float|vec2|vec3|vec4|int|bool)\s+(\w+)\s*=/g, 'var $1 =')
    .replace(/\bfloat\(/g, 'f32(')
    .replace(/\bint\(/g, 'i32(')
    .replace(/\bU\[/g, 'uni.v[');
}

const GL_HEAD = `#version 300 es
precision highp float;
precision highp int;
uniform vec4 U[${NU}];
uniform highp sampler2D T0;
out vec4 o;
#define atan2 atan
vec4 tap(vec2 uv) { return texture(T0, uv); }
float p1(int k, int r) { return texelFetch(T0, ivec2(k, r), 0).x; }
`;
const WG_HEAD = `
struct Uni { v: array<vec4f, ${NU}> };
@group(0) @binding(0) var<uniform> uni: Uni;
@group(0) @binding(1) var T0: texture_2d<f32>;
@group(0) @binding(2) var S0: sampler;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  var P = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0)); return vec4f(P[i], 0.0, 1.0); }
fn tap(uv: vec2f) -> vec4f { return textureSampleLevel(T0, S0, uv, 0.0); }
fn p1(k: i32, r: i32) -> f32 { return textureLoad(T0, vec2i(k, r), 0).x; }
`;
export const GL_VERT = `#version 300 es
void main() { vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0); gl_Position = vec4(p, 0.0, 1.0); }`;

/**
 * The three programs of a kind, for one language. `pass`: 'pre' | 'blur' | 'final'.
 * The final pass flips GL's upward y so the shared code always sees canvas px from the top.
 */
export function source(kind, pass, lang) {
  const body = pass === 'blur' ? BLUR : SHARED + KIND[kind] + (kind === 'end' ? END_PASSES : EDGE_PASSES);
  if (lang === 'glsl') {
    const main = pass === 'pre' ? 'o = pre(gl_FragCoord.xy);'
      : pass === 'blur' ? 'o = blurPass(gl_FragCoord.xy);'
      : 'o = vec4(shade(vec2(gl_FragCoord.x, U[0].y - gl_FragCoord.y)), 1.0);';
    return `${GL_HEAD}${body}\nvoid main() { ${main} }`;
  }
  const main = pass === 'pre' ? 'return pre(fc.xy);' : pass === 'blur' ? 'return blurPass(fc.xy);' : 'return vec4f(shade(fc.xy), 1.0);';
  return `${WG_HEAD}${wgsl(body)}\n@fragment fn fs(@builtin(position) fc: vec4f) -> @location(0) vec4f { ${main} }`;
}
