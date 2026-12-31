// The expression objects over the host: comps, layers, property groups and
// properties, read through a few natives:
//   __kind(id)          0 project, 1 comp, 2 layer, 3 group, 4 property
//   __child(id, s, a)   the child by index (number) or name; by attribute
//                       name (`position`, `transform`) when `a`; -1 if none
//   __up(id)            what holds it, -1 at the top
//   __link(id, name)    a link such as a layer's `parent`, -1 if none
//   __attr(id, name)    an attribute (`index`, `width`, `frameDuration`)
//   __valueAt(id, t, own)  the value at t; `own` is the property being baked,
//                       whose value is the one under its expression
//   __numKeys(id), __keyTime(id, n), __keyValue(id, n)
//   __rectAt(id, t, e)  the rectangle a layer's content covers [left, top,
//                       width, height]; with `e`, strokes and text boxes count
//   __this()            the property being baked
//   __vary(id, own)     marks the run as one that changes with time, unless
//                       the property holds one value at every time (-1: none)
//   __textPart(w)       the part an expression selector chooses: its index
//                       from 1 (w = 0) or the count (w = 1); fails outside one
//   __unknown(what)     fails: the run reads `what`, which the import cannot know
// `$time` is the run's time. Reading `time` marks the run; the objects
// read `$time` through `$now`, which marks it only when what they read
// at that time changes, so an expression of values that never change is
// known to give one value at every time.

var $H = 0.0005; // half the step of a numeric velocity, in seconds

// The run's time, for a read of `id` (-1: for anything else).
function $now(id, own) { __vary(id, own); return $time; }

function $node(id) {
  if (id < 0) return undefined;
  switch (__kind(id)) {
    case 1: return $comp(id);
    case 2: return $layer(id);
    case 3: return $group(id);
    default: return $prop(id);
  }
}
function $childOrThrow(id, sel, what) {
  var c = __child(id, $v(sel), false);
  if (c < 0) throw new Error(what + " " + JSON.stringify($v(sel)) + " not found");
  return c;
}
// A callable object whose unknown attributes resolve through the host.
// A function's own `name` and `length` must not hide the node's, so only
// the methods given and `$id` come from the object itself.
function $callable(id, call, methods) {
  var f = function (sel) { return call(sel); };
  return new Proxy(f, {
    get: function (t, k) {
      if (k === "$id") return id;
      if (typeof k !== "string") return t[k];
      if (Object.prototype.hasOwnProperty.call(methods, k)) return methods[k];
      var a = __attr(id, k);
      if (a !== undefined) return a;
      var c = __child(id, k, true);
      if (c >= 0) return $node(c);
      return k === "apply" || k === "call" || k === "bind" ? t[k] : undefined;
    }
  });
}
function $group(id) {
  return $callable(id, function (sel) { return $node($childOrThrow(id, sel, "property")); }, {
    propertyGroup: function (n) { return $up(id, n); }
  });
}
function $up(id, n) {
  var u = id;
  for (var i = 0; i < (n === undefined ? 1 : n); i++) u = __up(u);
  return $node(u);
}
function $layer(id) {
  return $callable(id, function (sel) { return $node($childOrThrow(id, sel, "property")); }, {
    effect: function (sel) { return $node($childOrThrow(__child(id, "effect", true), sel, "effect")); },
    mask: function (sel) { return $node($childOrThrow(__child(id, "mask", true), sel, "mask")); },
    content: function (sel) { return $node($childOrThrow(__child(id, "content", true), sel, "content")); },
    sourceRectAtTime: function (t, extents) {
      var r = __rectAt(id, t === undefined ? $now(-1, false) : $v(t), !!$v(extents));
      return { left: r[0], top: r[1], width: r[2], height: r[3] };
    },
    toComp: function (p, t) { return $space(id, p, t, true, false, false); },
    fromComp: function (p, t) { return $space(id, p, t, true, true, false); },
    toWorld: function (p, t) { return $space(id, p, t, false, false, false); },
    fromWorld: function (p, t) { return $space(id, p, t, false, true, false); },
    toCompVec: function (p, t) { return $space(id, p, t, true, false, true); },
    fromCompVec: function (p, t) { return $space(id, p, t, true, true, true); },
    toWorldVec: function (p, t) { return $space(id, p, t, false, false, true); },
    fromWorldVec: function (p, t) { return $space(id, p, t, false, true, true); },
    get parent() { return $node(__link(id, "parent")); },
    get hasParent() { return __link(id, "parent") >= 0; },
    get source() { return $node(__link(id, "source")); },
    get index() { return __attr(id, "index"); }
  });
}
function $comp(id) {
  return $callable(id, function (sel) { return $comp(id).layer(sel); }, {
    layer: function (sel, rel) {
      if (rel !== undefined) sel = $v(sel).index + $v(rel);
      else if (sel !== null && typeof sel === "function" && sel.$id !== undefined) return sel;
      return $layer($childOrThrow(id, sel, "layer"));
    }
  });
}

// Layer space. A matrix is a 3D affine map as 12 numbers, three rows of
// four, the fourth column the move. A layer's own matrix is the renderer's
// (`local_matrix` in nakkash-scene): move the anchor to the origin, scale,
// turn about Z, then Y, then X, then orient, then move to the position.
// Its world matrix is its parents' own matrices times its own.
var $IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
function $mul4(a, b) {
  var r = new Array(12);
  for (var i = 0; i < 3; i++) for (var j = 0; j < 4; j++) {
    var s = j === 3 ? a[i * 4 + 3] : 0;
    for (var k = 0; k < 3; k++) s += a[i * 4 + k] * b[k * 4 + j];
    r[i * 4 + j] = s;
  }
  return r;
}
function $turn(axis, degrees) {
  var r = degrees * Math.PI / 180, c = Math.cos(r), s = Math.sin(r);
  if (axis === 0) return [1, 0, 0, 0, 0, c, -s, 0, 0, s, c, 0];
  if (axis === 1) return [c, 0, s, 0, 0, 1, 0, 0, -s, 0, c, 0];
  return [c, -s, 0, 0, s, c, 0, 0, 0, 0, 1, 0];
}
// A transform property of layer `lid` at `t` (the run's time when
// undefined), as three numbers; `fallback` where the layer has none.
function $transform(lid, name, t, fallback) {
  var p = __child(lid, name, true);
  if (p < 0) return fallback;
  var own = p === __this();
  var v = __valueAt(p, t === undefined ? $now(p, own) : t, own);
  if (!$isArr(v)) return [v, v, v];
  return [v[0], v.length > 1 ? v[1] : 0, v.length > 2 ? v[2] : fallback[2]];
}
// Layer `lid`'s own matrix at `t`, and whether it is a 3D layer: one whose
// anchor point has a depth.
function $local(lid, t) {
  var a = __child(lid, "anchorPoint", true), own = a === __this();
  var raw = a < 0 ? 0 : __valueAt(a, t === undefined ? $now(a, own) : t, own);
  var three = $isArr(raw) && raw.length > 2;
  var anchor = $transform(lid, "anchorPoint", t, [0, 0, 0]);
  var position = $transform(lid, "position", t, [0, 0, 0]);
  var scale = $transform(lid, "scale", t, [100, 100, 100]);
  var m = [1, 0, 0, position[0], 0, 1, 0, position[1], 0, 0, 1, three ? position[2] : 0];
  if (three) {
    var o = $transform(lid, "orientation", t, [0, 0, 0]);
    m = $mul4(m, $turn(0, o[0])); m = $mul4(m, $turn(1, o[1])); m = $mul4(m, $turn(2, o[2]));
    m = $mul4(m, $turn(0, $transform(lid, "xRotation", t, [0, 0, 0])[0]));
    m = $mul4(m, $turn(1, $transform(lid, "yRotation", t, [0, 0, 0])[0]));
  }
  m = $mul4(m, $turn(2, $transform(lid, "rotation", t, [0, 0, 0])[0]));
  m = $mul4(m, [scale[0] / 100, 0, 0, 0, 0, scale[1] / 100, 0, 0, 0, 0, three ? scale[2] / 100 : 1, 0]);
  m = $mul4(m, [1, 0, 0, -anchor[0], 0, 1, 0, -anchor[1], 0, 0, 1, three ? -anchor[2] : 0]);
  return { m: m, three: three };
}
// The inverse of an affine matrix; one that flattens space has none, and
// gives numbers that are not finite.
function $invert(m) {
  var a = m[0], b = m[1], c = m[2], d = m[4], e = m[5], f = m[6], g = m[8], h = m[9], k = m[10];
  var A = e * k - f * h, B = f * g - d * k, C = d * h - e * g, det = a * A + b * B + c * C;
  var r = [A / det, (c * h - b * k) / det, (b * f - c * e) / det, 0,
           B / det, (a * k - c * g) / det, (c * d - a * f) / det, 0,
           C / det, (b * g - a * h) / det, (a * e - b * d) / det, 0];
  for (var i = 0; i < 3; i++) r[i * 4 + 3] = -(r[i * 4] * m[3] + r[i * 4 + 1] * m[7] + r[i * 4 + 2] * m[11]);
  return r;
}
// A point (or with `vec`, a direction) of layer `lid`'s space in its
// comp's (`comp`) or the world's at `t`, or back with `back`. A comp sees
// its 3D layers through its camera, which the import does not read, so a
// 3D layer's place in its comp cannot be known; its place in the world can.
// The result has as many numbers as the point given, two at least.
function $space(lid, point, t, comp, back, vec) {
  t = t === undefined ? undefined : $v(t);
  var p = $v(point), m = $IDENTITY, three = false;
  for (var l = lid, n = 0; l >= 0 && n < 1000; l = __link(l, "parent"), n++) {
    var local = $local(l, t);
    three = three || local.three;
    m = $mul4(local.m, m);
  }
  if (comp && three) __unknown("a 3D layer's place in its comp, which its camera decides");
  if (back) m = $invert(m);
  var x = p[0], y = p.length > 1 ? p[1] : 0, z = p.length > 2 ? p[2] : 0, w = vec ? 0 : 1;
  var out = [0, 1, 2].map(function (i) { return m[i * 4] * x + m[i * 4 + 1] * y + m[i * 4 + 2] * z + m[i * 4 + 3] * w; });
  return out.slice(0, Math.max(2, p.length));
}

// Properties are their value, with the property's methods on it.
var $PropMethods = {
  valueAtTime: function (t) { return __valueAt(this.$id, $v(t), this.$own); },
  velocityAtTime: function (t) { return $velocity(this.$id, $v(t), this.$own); },
  key: function (n) { return $key(this.$id, $v(n)); },
  nearestKey: function (t) { return $nearestKey(this.$id, $v(t)); },
  loopOut: function (type, n) { return $loop(this.$id, true, type, n, undefined); },
  loopIn: function (type, n) { return $loop(this.$id, false, type, n, undefined); },
  loopOutDuration: function (type, d) { return $loop(this.$id, true, type, 0, d); },
  loopInDuration: function (type, d) { return $loop(this.$id, false, type, 0, d); },
  propertyGroup: function (n) { return $up(this.$id, n); },
  smooth: function (width, samples, t) { return $smooth(this.$id, this.$own, width, samples, t); },
  wiggle: function (f, a, o, m, t) { return $wiggle(this.$id, this.$own, f, a, o, m, t); }
};
var $PropGetters = {
  value: function () { return __valueAt(this.$id, $now(this.$id, this.$own), this.$own); },
  velocity: function () { return $velocity(this.$id, $now(this.$id, this.$own), this.$own); },
  speed: function () { return length($velocity(this.$id, $now(this.$id, this.$own), this.$own)); },
  numKeys: function () { return __numKeys(this.$id); },
  propertyIndex: function () { return __attr(this.$id, "propertyIndex"); },
  name: function () { return __attr(this.$id, "name"); }
};
function $decorate(proto) {
  for (var k in $PropMethods) proto[k] = $PropMethods[k];
  for (var g in $PropGetters) Object.defineProperty(proto, g, { get: $PropGetters[g] });
  return proto;
}
var $ArrayProp = $decorate(Object.create(Array.prototype));
var $NumberProp = $decorate({
  valueOf: function () { return this.$value; },
  toString: function () { return String(this.$value); },
  toFixed: function (d) { return this.$value.toFixed(d); }
});
// Text reads as a string object, as source text does in the original: its
// length, its characters by index and every string method, with the
// property's own methods beside them.
var $TextProp = $decorate(Object.create(String.prototype));
// A path: its vertices and tangents under `$path`, read through the calls
// the language has. A property that is one reads them at a time as well.
var $Path = {};
var $PathProp = $decorate({});
["points", "inTangents", "outTangents", "isClosed"].forEach(function (part) {
  var of = function (path) {
    var v = path.$path[part];
    return $isArr(v) ? v.map(function (p) { return p.slice(); }) : v;
  };
  $Path[part] = function () { return of(this); };
  $PathProp[part] = function (t) {
    return of(t === undefined ? this : __valueAt(this.$id, $v(t), this.$own));
  };
});
// The place at `share` of a path's length and the direction it runs there.
// Each side is measured over straight pieces, as fine as a curve is drawn.
var $PIECES = 64;
function $along(path, share) {
  var d = path.$path, n = d.points.length, places = [d.points[0]], ends = [0];
  for (var i = 0; i < (d.isClosed ? n : n - 1); i++) {
    var j = (i + 1) % n, a = d.points[i], b = d.points[j], o = d.outTangents[i], e = d.inTangents[j];
    for (var k = 1; k <= $PIECES; k++) {
      var t = k / $PIECES, u = 1 - t, at = [0, 1].map(function (x) {
        return u * u * u * a[x] + 3 * u * u * t * (a[x] + o[x]) + 3 * u * t * t * (b[x] + e[x]) + t * t * t * b[x];
      });
      var last = places[places.length - 1], step = Math.hypot(at[0] - last[0], at[1] - last[1]);
      if (step > 0) { places.push(at); ends.push(ends[ends.length - 1] + step); }
    }
  }
  if (places.length < 2) return { place: places[0] || [0, 0], way: [0, 0] };
  var whole = ends[ends.length - 1], to = Math.min(Math.max(share, 0), 1) * whole, low = 1, high = ends.length - 1;
  while (low < high) { var mid = (low + high) >> 1; if (ends[mid] < to) low = mid + 1; else high = mid; }
  var from = places[low - 1], next = places[low], long = ends[low] - ends[low - 1], part = (to - ends[low - 1]) / long;
  return {
    place: [0, 1].map(function (x) { return from[x] + (next[x] - from[x]) * part; }),
    way: [0, 1].map(function (x) { return (next[x] - from[x]) / long; })
  };
}
[["pointOnPath", function (at) { return at.place; }],
 ["tangentOnPath", function (at) { return at.way; }],
 ["normalOnPath", function (at) { return [-at.way[1], at.way[0]]; }]].forEach(function (call) {
  $Path[call[0]] = function (share) { return call[1]($along(this, share === undefined ? 0.5 : $v(share))); };
  $PathProp[call[0]] = function (share, t) {
    var path = t === undefined ? this : __valueAt(this.$id, $v(t), this.$own);
    return $Path[call[0]].call(path, share);
  };
});
function $prop(id) {
  var own = id === __this();
  var v = __valueAt(id, $now(id, own), own), o;
  if ($isArr(v)) { o = v.slice(); Object.setPrototypeOf(o, $ArrayProp); }
  else if (typeof v === "string") { o = new String(v); Object.setPrototypeOf(o, $TextProp); o.$value = v; }
  else if (v && v.$path) { o = Object.create($PathProp); o.$path = v.$path; }
  else { o = Object.create($NumberProp); o.$value = v; }
  Object.defineProperty(o, "$id", { value: id });
  Object.defineProperty(o, "$own", { value: own });
  return o;
}
function $velocity(id, t, own) {
  return $div($sub(__valueAt(id, t + $H, own), __valueAt(id, t - $H, own)), 2 * $H);
}

// Keys: their time, index and value, and the value's components by index;
// a component the value lacks throws, as scripts that probe it expect.
// A marker key carries its marker's fields, and a marker is found by its
// comment too: `marker.key("Out")`.
function $key(id, n) {
  if (typeof n === "string") n = $markerNamed(id, n);
  if (!(n >= 1 && n <= __numKeys(id))) throw new Error("key " + n + " out of range");
  var v = __keyValue(id, n), k = { time: __keyTime(id, n), index: n, value: v };
  if (v !== null && typeof v === "object" && v.$marker) {
    for (var f in v) if (f !== "$marker") k[f] = v[f];
    return k;
  }
  var dims = $isArr(v) ? v.length : 1;
  for (var i = 0; i < 4; i++) {
    if (i < dims) k[i] = $isArr(v) ? v[i] : v;
    else Object.defineProperty(k, i, { get: function () { throw new Error("index out of range"); } });
  }
  return k;
}
function $markerNamed(id, name) {
  for (var i = 1; i <= __numKeys(id); i++) {
    var v = __keyValue(id, i);
    if (v !== null && typeof v === "object" && v.$marker && v.comment === name) return i;
  }
  throw new Error("no marker named " + name);
}
function $nearestKey(id, t) {
  var n = __numKeys(id), best = 1;
  if (n < 1) throw new Error("the property has no keys");
  for (var i = 2; i <= n; i++) if (Math.abs(__keyTime(id, i) - t) < Math.abs(__keyTime(id, best) - t)) best = i;
  return $key(id, best);
}

// Loops past the last key (out) or before the first (in).
function $loop(id, out, type, count, duration) {
  type = type === undefined ? "cycle" : String($v(type));
  count = count === undefined ? 0 : $v(count);
  var n = __numKeys(id), own = id === __this(), time = $now(id, own);
  if (n < 2) return __valueAt(id, time, own);
  var first = __keyTime(id, 1), last = __keyTime(id, n), start, end;
  if (out) {
    if (time <= last) return __valueAt(id, time, own);
    end = last;
    start = duration !== undefined && $v(duration) > 0 ? last - $v(duration)
      : count > 0 && count < n ? __keyTime(id, n - count) : first;
  } else {
    if (time >= first) return __valueAt(id, time, own);
    start = first;
    end = duration !== undefined && $v(duration) > 0 ? first + $v(duration)
      : count > 0 && count < n ? __keyTime(id, 1 + count) : last;
  }
  var span = end - start;
  if (!(span > 0)) return __valueAt(id, time, own);
  var at = function (t) { return __valueAt(id, t, own); };
  if (type === "continue") {
    var edge = out ? end : start, v = $velocity(id, out ? edge - $H : edge + $H, own);
    return $add(at(edge), $mul(v, time - edge));
  }
  var d = out ? time - start : end - time, cycles = Math.floor(d / span), frac = d - cycles * span;
  if (type === "pingpong") {
    var forward = cycles % 2 === 0;
    if (out) return at(forward ? start + frac : end - frac);
    return at(forward ? end - frac : start + frac);
  }
  if (type === "offset") {
    var delta = $sub(at(end), at(start));
    if (out) return $add(at(start + frac), $mul(delta, cycles));
    return $sub(at(end - frac), $mul(delta, cycles + 1));
  }
  return at(out ? start + frac : end - frac);
}

function $smooth(id, own, width, samples, t) {
  width = width === undefined ? 0.2 : $v(width);
  samples = samples === undefined ? 5 : $v(samples);
  t = t === undefined ? $now(id, own) : $v(t);
  if (samples < 2) return __valueAt(id, t, own);
  var sum = 0;
  for (var i = 0; i < samples; i++) sum = $add(sum, __valueAt(id, t - width / 2 + width * i / (samples - 1), own));
  return $div(sum, samples);
}

function $wiggle(id, own, freq, amp, octaves, mult, t) {
  freq = $v(freq); amp = $v(amp);
  octaves = octaves === undefined ? 1 : $v(octaves);
  mult = mult === undefined ? 0.5 : $v(mult);
  t = t === undefined ? $now(-1, false) : $v(t);
  var v = __valueAt(id, t, own), dims = $isArr(v) ? v.length : 1, out = $isArr(v) ? v.slice() : v;
  for (var d = 0; d < dims; d++) {
    var sum = 0, a = 1, f = freq;
    for (var o = 0; o < Math.max(1, Math.floor(octaves)); o++) { sum += a * __noise(id, d, o, t * f); a *= mult; f *= 2; }
    if ($isArr(out)) out[d] += amp * sum; else out += amp * sum;
  }
  return out;
}

// What an expression may name without a layer in front: the property it
// is on, and the layer and comp holding it.
var $over = {};
function $global(name, get) {
  Object.defineProperty(globalThis, name, {
    get: function () { return name in $over ? $over[name] : get(); },
    set: function (v) { $over[name] = v; },
    configurable: false
  });
}
function $thisLayer() { var u = __this(); while (u >= 0 && __kind(u) !== 2) u = __up(u); return $layer(u); }
function $thisComp() { var u = __this(); while (u >= 0 && __kind(u) !== 1) u = __up(u); return $comp(u); }
$global("thisProperty", function () { return $prop(__this()); });
$global("thisLayer", function () { return $thisLayer(); });
$global("thisComp", function () { return $thisComp(); });
$global("value", function () { return __valueAt(__this(), $now(__this(), true), true); });
$global("velocity", function () { return $velocity(__this(), $now(__this(), true), true); });
$global("numKeys", function () { return __numKeys(__this()); });
// An expression selector's part: its index from 1 and the count. The
// selectors before it, which `selectorValue` reads, choose every part fully:
// the bake only takes an expression selector that comes first.
$global("textIndex", function () { return __textPart(0); });
$global("textTotal", function () { return __textPart(1); });
$global("selectorValue", function () { __textPart(0); return [100, 100, 100]; });
["index", "inPoint", "outPoint", "startTime", "width", "height", "name", "hasParent", "parent",
 "source", "transform", "anchorPoint", "position", "scale", "rotation", "opacity", "marker", "text",
 "timeRemap"].forEach(function (n) { $global(n, function () { return $thisLayer()[n]; }); });
function comp(name) { return $comp($childOrThrow(__project(), name, "comp")); }
function key(n) { return $key(__this(), $v(n)); }
function nearestKey(t) { return $nearestKey(__this(), $v(t)); }
function valueAtTime(t) { return __valueAt(__this(), $v(t), true); }
function velocityAtTime(t) { return $velocity(__this(), $v(t), true); }
function loopOut(type, n) { return $loop(__this(), true, type, n, undefined); }
function loopIn(type, n) { return $loop(__this(), false, type, n, undefined); }
function loopOutDuration(type, d) { return $loop(__this(), true, type, 0, d); }
function loopInDuration(type, d) { return $loop(__this(), false, type, 0, d); }
function smooth(w, s, t) { return $smooth(__this(), true, w, s, t); }
function wiggle(f, a, o, m, t) { return $wiggle(__this(), true, f, a, o, m, t); }
function effect(sel) { return $thisLayer().effect(sel); }
function mask(sel) { return $thisLayer().mask(sel); }
function content(sel) { return $thisLayer().content(sel); }
function sourceRectAtTime(t, extents) { return $thisLayer().sourceRectAtTime(t, extents); }
["toComp", "fromComp", "toWorld", "fromWorld", "toCompVec", "fromCompVec", "toWorldVec", "fromWorldVec"]
  .forEach(function (n) { globalThis[n] = function (p, t) { return $thisLayer()[n](p, t); }; });
// A path from its vertices and their tangents, each tangent an offset from
// its vertex; tangents not given are none. The language's defaults: a
// 100 px square, closed.
function createPath(points, inTangents, outTangents, isClosed) {
  points = points === undefined ? [[0, 0], [100, 0], [100, 100], [0, 100]] : $v(points);
  inTangents = inTangents === undefined ? [] : $v(inTangents);
  outTangents = outTangents === undefined ? [] : $v(outTangents);
  var pair = function (list, i) {
    var p = $v(list[i]);
    return $isArr(p) ? [Number($v(p[0])), Number($v(p[1]))] : [0, 0];
  };
  var path = { points: [], inTangents: [], outTangents: [], isClosed: isClosed === undefined ? true : !!$v(isClosed) };
  for (var i = 0; i < points.length; i++) {
    path.points.push(pair(points, i));
    path.inTangents.push(i < inTangents.length ? pair(inTangents, i) : [0, 0]);
    path.outTangents.push(i < outTangents.length ? pair(outTangents, i) : [0, 0]);
  }
  var made = Object.create($Path);
  made.$path = path;
  return made;
}
function posterizeTime(fps) { fps = $v(fps); if (fps > 0) $time = Math.floor($time * fps + 1e-9) / fps; return fps; }
function seedRandom(offset, timeless) { __seedRandom($v(offset), !!timeless); }
function random(a, b) {
  a = $v(a); b = $v(b);
  if (a === undefined) return __random();
  if (b === undefined) return $isArr(a) ? a.map(function (x) { return x * __random(); }) : a * __random();
  if ($isArr(a)) return a.map(function (x, i) { return x + (b[i] - x) * __random(); });
  return a + (b - a) * __random();
}
function gaussRandom(a, b) {
  var g = function () { var u = 0; for (var i = 0; i < 12; i++) u += __random(); return (u - 6) / 6 * 0.5 + 0.5; };
  a = $v(a); b = $v(b);
  if (a === undefined) return g();
  if (b === undefined) return $isArr(a) ? a.map(function (x) { return x * g(); }) : a * g();
  if ($isArr(a)) return a.map(function (x, i) { return x + (b[i] - x) * g(); });
  return a + (b - a) * g();
}
function noise(p) { p = $v(p); return __noise(-1, 0, 0, $isArr(p) ? p[0] + 31.7 * (p[1] || 0) + 57.3 * (p[2] || 0) : p); }

// Runs leave nothing behind: every global a run made goes, and the
// overrides of the names above are cleared.
var $baseline = {};
function $mark() { Object.getOwnPropertyNames(globalThis).forEach(function (k) { $baseline[k] = true; }); }
function $reset() {
  $over = {};
  var names = Object.getOwnPropertyNames(globalThis);
  for (var i = 0; i < names.length; i++) {
    var k = names[i];
    if ($baseline[k] === true) continue;
    if (!delete globalThis[k]) globalThis[k] = undefined;
  }
}
