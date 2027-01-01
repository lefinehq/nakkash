/**
 * Type definitions mirroring `nakkash-format`'s scene JSON document grammar.
 *
 * Every field name and allowed choice matches `crates/nakkash-format/src/` so
 * scenes constructed with `@nakkash/sdk` pass `nakkash check` without drift.
 */

/** A 2D point `[x, y]` in pixels. */
export type Point2D = [number, number];

/** A 3D orientation `[x, y, z]` in degrees. */
export type Orientation3D = [number, number, number];

/** A colour written as a hex string (`#RRGGBB`, `#RRGGBBAA`), named colour, or RGBA floats `[0..1]`. */
export type ColorValue =
  | string
  | [number, number, number]
  | [number, number, number, number];

/** A time value accepted by `nakkash`: frame count, `"12f"`, `"1.5s"`, or label arithmetic (`"hook+4f"`). */
export type TimeValue = number | `${number}f` | `${number}s` | (string & {});

/** A layer time span such as `"0f-60f"` or `"intro-outro"`. */
export type SpanValue = `${string}-${string}` | (string & {});

/** Canvas size shorthand (`"1080p"`, `"4k"`, `"1920x1080"`). */
export type SizeSpec =
  | "720p"
  | "1080p"
  | "4k"
  | `${number}x${number}`
  | (string & {});

/** Shutter shorthand (`"<angle> <phase> <samples>"`, e.g. `"180 -90 8"`). */
export type ShutterSpec = `${number} ${number} ${number}` | (string & {});

/** All 23 layer and finish blend modes supported by `nakkash-format`. */
export type BlendMode =
  | "normal"
  | "multiply"
  | "screen"
  | "overlay"
  | "darken"
  | "lighten"
  | "color-dodge"
  | "color-burn"
  | "hard-light"
  | "soft-light"
  | "difference"
  | "exclusion"
  | "hue"
  | "saturation"
  | "color"
  | "luminosity"
  | "add"
  | "linear-light"
  | "subtract"
  | "stencil-alpha"
  | "stencil-luma"
  | "silhouette-alpha"
  | "silhouette-luma";

/** How a layer orients itself automatically on top of its own rotation. */
export type AutoOrient = "off" | "path" | "camera";

/** Every check rule that a layer can mark as `"intended"`. */
export type CheckRule =
  | "offscreen"
  | "unsafe"
  | "judder"
  | "jump"
  | "text_hold"
  | "easing"
  | "contrast"
  | "overlap"
  | "no_frame"
  | "upscale"
  | "small_text"
  | "unseen"
  | "sound_cut"
  | "no_sound";

/** Per-layer check rule overrides (`"intended"` suppresses findings on that rule). */
export type CheckOverrides = Partial<Record<CheckRule, "intended">>;

/** Easing curve shape prefix. */
export type CurveShape = "in" | "out" | "in-out" | "out-in";

/** Easing curve family suffix. */
export type CurveFamily =
  | "quad"
  | "cubic"
  | "quart"
  | "quint"
  | "sine"
  | "circ"
  | "expo"
  | "back"
  | "elastic"
  | "bounce";

/** Built-in named easing curves. */
export type NamedCurve =
  | "linear"
  | "hold"
  | "ease"
  | "ease-in"
  | "ease-out"
  | "ease-in-out"
  | `${CurveShape}-${CurveFamily}`;

/** Any valid easing curve string accepted by `nakkash-format`. */
export type CurveSpec =
  | NamedCurve
  | `cubic(${string})`
  | `spring(${string})`
  | `steps(${string})`
  | `speed(${string})`
  | `${CurveShape}-back(${number})`
  | `${CurveShape}-elastic(${number},${number})`
  | (string & {});

/** Built-in entrance/exit preset names (`presets.json`). */
export type PresetName =
  | "fade"
  | "fade-up"
  | "fade-down"
  | "fade-left"
  | "fade-right"
  | "pop"
  | "spin-in"
  | "rise"
  | "slam"
  | "push-up"
  | "push-down"
  | "push-left"
  | "push-right"
  | "swing-in";

/** Entrance or exit behaviour shorthand, e.g. `"fade-up 40px 12f out-cubic"`. */
export type BehaviourSpec = `${PresetName}${string}` | (string & {});

/** Track repeat mode after its final keyframe. */
export type RepeatMode = "cycle" | "ping-pong" | "continue" | "offset";

/** Scalar or tuple keyframe value (or rest-relative string such as `"rest+40"`). */
export type AnimValue = number | Point2D | Orientation3D | ColorValue | string;

/** Tuple keyframe: `[time, value]` or `[time, value, curve]`. */
export type KeyframeTuple<T = AnimValue> =
  | [TimeValue, T]
  | [TimeValue, T, CurveSpec | CurveSpec[]];

/** Object keyframe supporting spatial path tangents. */
export interface KeyframeObject<T = AnimValue> {
  t: TimeValue;
  v: T;
  curve?: CurveSpec | CurveSpec[];
  path?: [Point2D, Point2D];
}

/** One keyframe entry in a key list. */
export type Keyframe<T = AnimValue> = KeyframeTuple<T> | KeyframeObject<T>;

/** A track object with explicit repeat behaviour. */
export interface RepeatingTrack<T = AnimValue> {
  keys: Keyframe<T>[];
  repeat?: RepeatMode;
}

/** An animation track: shorthand string, key list, or repeating key object. */
export type AnimTrack<T = AnimValue> =
  | string
  | Keyframe<T>[]
  | RepeatingTrack<T>;

/** Map of property or component names to animation tracks. */
export type AnimMap = Record<string, AnimTrack>;

/** Text style keys accepted in `style`, `runs`, and `paragraphs`. */
export interface TextStyle {
  font?: string;
  italic?: boolean;
  fill?: ColorValue;
  stroke?: ColorValue;
  "stroke-width"?: number;
  paint?: "fill-over-stroke" | "stroke-over-fill";
  tracking?: number;
  kerning?: boolean | "metrics" | "optical" | "none";
  /** Kerns by pair of characters for optical kerning, in thousandths of an em. */
  "optical-pairs"?: Record<string, number>;
  "horizontal-scale"?: number;
  "vertical-scale"?: number;
  leading?: number | "auto";
  baseline?: number;
  caps?: "normal" | "all" | "small";
  script?: "normal" | "super" | "sub";
  "faux-bold"?: boolean;
  "faux-italic"?: boolean;
  lang?: string;
  align?: "left" | "center" | "right" | "justify-left" | "justify-center" | "justify-right" | "justify";
  "indent-first"?: number;
  "indent-start"?: number;
  "indent-end"?: number;
  "space-before"?: number;
  "space-after"?: number;
  "auto-leading"?: number;
  "anchor-by"?: "char" | "word" | "line" | "all";
  "anchor-align"?: Point2D;
  path?: string;
  "path-reverse"?: boolean;
  "path-perpendicular"?: boolean;
  "path-force-align"?: boolean;
  "path-margins"?: [number, number];
  "paint-across"?: boolean;
  range?: [number, number];
  [key: string]: unknown;
}

/** Stagger order for text animators and shape repeaters. */
export type StaggerOrder = "first" | "last" | "center" | "edges" | "random";

/** Text unit granularity for animators and staggered behaviours. */
export type TextPartUnit = "char" | "char-no-space" | "word" | "line";

/** Selector inside a text `animator` item. */
export interface TextSelectorItem {
  range?: TextPartUnit | [number, number] | number;
  start?: number;
  end?: number;
  offset?: number;
  shape?: "square" | "ramp-up" | "ramp-down" | "triangle" | "round" | "smooth";
  smoothness?: number;
  "ease-high"?: number;
  "ease-low"?: number;
  randomize?: boolean;
  seed?: number;
  anim?: AnimMap;
  [key: string]: unknown;
}

/** One entry in a text layer's `animate` list. */
export interface TextAnimatorItem {
  id?: string;
  hidden?: boolean;
  animator: TextSelectorItem[];
  by?: TextPartUnit;
  order?: StaggerOrder;
  stagger?: number;
  seed?: number;
  position?: Point2D;
  anchor?: Point2D;
  scale?: number | Point2D;
  rotate?: number;
  skew?: number;
  "skew-axis"?: number;
  opacity?: number;
  fill?: ColorValue;
  stroke?: ColorValue;
  "stroke-width"?: number;
  tracking?: number;
  blur?: number | Point2D;
  anim?: AnimMap;
  [key: string]: unknown;
}

/** One colour stop in a `gradient-fill` or `gradient-stroke`. */
export interface GradientStop {
  stop: ColorValue;
  offset?: number;
  opacity?: number;
}

/** One shape, paint, group, or path-modifier item inside `shapes`. */
export interface ShapeItem {
  id?: string;
  hidden?: boolean;
  anim?: AnimMap;
  group?: ShapeItem[];
  rect?: Point2D;
  ellipse?: Point2D;
  star?: number;
  path?: string;
  round?: number;
  position?: Point2D;
  anchor?: Point2D;
  scale?: number | Point2D;
  rotate?: number;
  opacity?: number;
  fill?: ColorValue;
  stroke?: ColorValue;
  width?: number;
  cap?: "butt" | "round" | "square";
  join?: "miter" | "round" | "bevel";
  rule?: "non-zero" | "even-odd";
  "gradient-fill"?: GradientStop[];
  "gradient-stroke"?: GradientStop[];
  type?: "linear" | "radial";
  /** How colour and opacity mix between gradient stops that are not equally opaque. */
  mix?: "premultiplied" | "straight";
  /** Which way round a `rect`, `ellipse` or `star` runs. */
  direction?: "clockwise" | "counterclockwise";
  start?: Point2D;
  end?: Point2D;
  trim?: [number, number] | number;
  offset?: number;
  mode?: string;
  repeater?: number;
  stagger?: number;
  order?: StaggerOrder;
  [key: string]: unknown;
}

/** One effect item inside a layer's `fx` or `finish` stack. */
export interface EffectItem {
  id?: string;
  hidden?: boolean;
  anim?: AnimMap;
  "gaussian-blur"?: number;
  /** What a `gaussian-blur` averages: the values as they are, or light. */
  space?: "gamma" | "linear";
  "box-blur"?: number;
  "directional-blur"?: number;
  "radial-blur"?: number;
  prism?: number;
  "simplex-noise"?: number;
  "row-slip"?: number;
  "lens-distortion"?: number;
  grain?: number;
  "drop-shadow"?: ColorValue;
  "inner-shadow"?: ColorValue;
  glow?: number;
  ramp?: ColorValue;
  fill?: ColorValue;
  tint?: ColorValue;
  exposure?: number;
  grade?: number;
  vignette?: number;
  "corner-pin"?: Point2D;
  pivots?: string;
  [key: string]: unknown;
}

/** A mask item inside a layer's `mask` list. */
export interface MaskItem {
  id?: string;
  hidden?: boolean;
  path?: string;
  rect?: Point2D;
  ellipse?: Point2D;
  mode?: "add" | "subtract" | "intersect" | "lighten" | "darken" | "difference" | "none";
  inverted?: boolean;
  opacity?: number;
  feather?: number | Point2D;
  expand?: number;
  anim?: AnimMap;
  [key: string]: unknown;
}

/** Light layer kind. */
export type LightKind = "directional" | "point" | "spot" | "ambient";

/** One layer in a scene or composition, matching `LayerDoc` + `LAYER_ROWS`. */
export interface LayerDoc {
  id: string;
  inherits?: string | string[];

  // Content kinds (pick at most one)
  text?: string;
  rect?: string;
  shapes?: ShapeItem[];
  comp?: string;
  overrides?: Record<string, unknown>;
  image?: string | null;
  video?: string | null;
  audio?: string;
  pivot?: boolean;
  camera?: boolean;
  light?: LightKind;
  falloff?: "none" | "smooth" | "inverse-square";
  sphere?: number;
  "bevel-shape"?: "round" | "chamfer";
  bone?: string;

  // Text settings
  font?: string;
  fill?: ColorValue | Record<string, unknown>;
  style?: TextStyle;
  runs?: TextStyle[];
  paragraphs?: TextStyle[];
  box?: Point2D;
  crop?: [number, number, number, number];
  continuous?: boolean;
  fit?: string;
  "frame-rate"?: number;
  cutout?: unknown;
  tracks?: unknown;
  animate?: TextAnimatorItem[];

  // Placement & choreography
  at?: string;
  position?: Point2D;
  anchor?: Point2D;
  scale?: number | Point2D;
  rotate?: number;
  opacity?: number;
  volume?: number;
  /** The sounds its own comes down under while they are heard: `"voice"`, `"line-1 line-2 12dB"` or
   * `"kick 6dB attack 0s hold 0s release 0.15s"`. */
  duck?: string;
  in?: BehaviourSpec;
  out?: BehaviourSpec;
  anim?: AnimMap;
  parent?: string;
  ik?: string;
  span?: SpanValue;
  offset?: TimeValue;
  stretch?: number;
  remap?: number;

  // Masks, effects, compositing
  mask?: MaskItem[];
  fx?: EffectItem[];
  finish?: EffectItem[];
  adjust?: boolean;
  collapse?: boolean;
  hidden?: boolean;
  matte?: string;
  blend?: BlendMode;
  mblur?: boolean;

  // 3D, camera, light, material, solid
  "3d"?: boolean;
  "auto-orient"?: AutoOrient;
  along?: string;
  "along-progress"?: number;
  z?: number;
  "anchor-z"?: number;
  "scale-z"?: number;
  "rotate-x"?: number;
  "rotate-y"?: number;
  orient?: Orientation3D;
  zoom?: number;
  target?: Point2D;
  "target-z"?: number;
  "focus-distance"?: number;
  color?: ColorValue;
  intensity?: number;
  radius?: number;
  cone?: number;
  "cone-feather"?: number;
  "cone-spill"?: number;
  shadow?: number;
  "shadow-softness"?: number;
  "shadow-bias"?: number;
  "sweep-start"?: number;
  "sweep-end"?: number;
  ambient?: number;
  diffuse?: number;
  specular?: number;
  shininess?: number;
  metal?: number;
  rim?: number;
  "rim-power"?: number;
  bands?: number;
  "band-softness"?: number;
  "specular-color"?: ColorValue;
  "two-sided"?: number;
  extrude?: number;
  bevel?: number;
  side?: ColorValue;
  "bevel-depth"?: number;
  "bevel-out"?: number;
  "bevel-back"?: number;
  roll?: number;

  // Check & camera visibility
  check?: CheckOverrides;
  "seen-by"?: string | string[];
  "hidden-from"?: string | string[];

  [key: string]: unknown;
}

/** One reusable composition inside `scene.comps`. */
export interface CompDoc {
  size?: SizeSpec;
  fps?: number;
  dur: TimeValue;
  bg?: ColorValue;
  shutter?: ShutterSpec;
  labels?: Record<string, TimeValue>;
  slots?: Record<string, unknown>;
  layers: LayerDoc[];
}

/** A custom preset body mapping property targets to start values (`"+d"`, `0`, etc.). */
export type PresetBody = Record<string, number | "+d" | "-d" | "+h" | "-h" | "+w" | "-w">;

/** The root nakkash scene document (`nakkash: 1`). */
export interface SceneDoc {
  nakkash: 1;
  size: SizeSpec;
  fps: number;
  dur: TimeValue;
  bg?: ColorValue;
  shutter?: ShutterSpec;
  labels?: Record<string, TimeValue>;
  presets?: Record<string, PresetBody>;
  styles?: Record<string, Record<string, unknown>>;
  eases?: Record<string, CurveSpec>;
  fonts?: string[];
  slots?: Record<string, unknown>;
  roles?: Record<string, unknown>;
  locks?: Record<string, unknown>;
  looks?: Record<string, unknown>;
  comps?: Record<string, CompDoc>;
  layers: LayerDoc[];
}
