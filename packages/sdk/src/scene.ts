/**
 * Fluent scene, composition, and beat timeline builders.
 *
 * `createScene` owns a design-space `Scaler` (for example 1920x1080 at
 * `scale = 1`, scaling cleanly to 3840x2160 at `scale = 2`). `scene.beat(...)`
 * and `scene.timeline()` create one composition per beat and wire the root
 * `comp` layer with matching `span` and `offset`, keeping every beat's local
 * timeline anchored at frame 0.
 */

import { type AtX, type AtY, Scaler } from "./geometry.ts";
import { f, localSpan, roundNum, span, toFrames } from "./time.ts";
import type {
  AnimMap,
  AutoOrient,
  BehaviourSpec,
  BlendMode,
  CheckOverrides,
  ColorValue,
  CompDoc,
  CurveSpec,
  EffectItem,
  LayerDoc,
  LightKind,
  MaskItem,
  Orientation3D,
  Point2D,
  PresetBody,
  SceneDoc,
  ShapeItem,
  ShutterSpec,
  SpanValue,
  TextAnimatorItem,
  TextStyle,
  TimeValue,
} from "./types.ts";

/** Frames per second when a scene says none, as the scene format has it. */
const DEFAULT_FPS = 30;

/** Common placement, timing, and compositing options shared by builder methods. */
export interface BaseLayerOptions {
  id: string;
  inherits?: string | string[];
  at?: string | [AtX, AtY];
  /** Design-space position `[x, y]` (scaled by the comp's `Scaler`). */
  position?: Point2D;
  /** Design-space anchor `[x, y]` (scaled by the comp's `Scaler`). */
  anchor?: Point2D;
  scale?: number | Point2D;
  rotate?: number;
  opacity?: number;
  in?: BehaviourSpec;
  out?: BehaviourSpec;
  anim?: AnimMap;
  parent?: string;
  span?: SpanValue;
  offset?: TimeValue;
  stretch?: number;
  remap?: number;
  mask?: MaskItem[];
  fx?: EffectItem[];
  finish?: EffectItem[];
  collapse?: boolean;
  hidden?: boolean;
  matte?: string;
  blend?: BlendMode;
  mblur?: boolean;
  threeD?: boolean;
  autoOrient?: AutoOrient;
  along?: string;
  /** Design-space depth `z` (scaled by the comp's `Scaler`). */
  z?: number;
  anchorZ?: number;
  scaleZ?: number;
  rotateX?: number;
  rotateY?: number;
  orient?: Orientation3D;
  ambient?: number;
  diffuse?: number;
  specular?: number;
  shininess?: number;
  metal?: number;
  rim?: number;
  rimPower?: number;
  bands?: number;
  bandSoftness?: number;
  check?: CheckOverrides;
  seenBy?: string | string[];
  hiddenFrom?: string | string[];
}

/** Options for `comp.text(...)`. */
export interface TextLayerOptions extends BaseLayerOptions {
  text: string;
  /** Explicit font shorthand (bypasses `fontFamily`/`fontSize`/`weight`). */
  font?: string;
  /** Font family or PostScript name (default `"Inter Variable"`). */
  fontFamily?: string;
  /** Design-space font size in px (scaled automatically). */
  fontSize?: number;
  /** Font weight (e.g. `400`, `600`, `700`). */
  weight?: number | string;
  fill?: ColorValue;
  /** Text alignment shorthand merged into `style.align`. */
  align?: TextStyle["align"];
  /** Tracking in thousandths of an em. */
  tracking?: number;
  /** Design-space leading in px (scaled automatically) or `"auto"`. */
  leading?: number | "auto";
  style?: TextStyle;
  runs?: TextStyle[];
  paragraphs?: TextStyle[];
  /** Design-space text box `[width, height]` (scaled automatically). */
  box?: Point2D;
  fit?: string;
  animate?: TextAnimatorItem[];
}

/** Options for `comp.rect(...)`. */
export interface RectLayerOptions extends BaseLayerOptions {
  /** Design-space width in px (scaled automatically). */
  w: number;
  /** Design-space height in px (scaled automatically). */
  h: number;
  /** Design-space corner radius in px (scaled automatically). */
  radius?: number;
  fill?: ColorValue;
  extrude?: number;
  bevel?: number;
  bevelShape?: "round" | "chamfer";
  side?: ColorValue;
}

/** Options for `comp.shapes(...)`. */
export interface ShapesLayerOptions extends BaseLayerOptions {
  shapes: ShapeItem[];
  extrude?: number;
  bevel?: number;
  bevelShape?: "round" | "chamfer";
  side?: ColorValue;
}

/** Options for `comp.compLayer(...)`. */
export interface CompLayerOptions extends BaseLayerOptions {
  comp: string;
  overrides?: Record<string, unknown>;
  volume?: number;
  /** The sounds its own comes down under while they are heard: `"voice"` or `"line-1 line-2 12dB"`. */
  duck?: string;
}

/** Options for `comp.image(...)`. */
export interface ImageLayerOptions extends BaseLayerOptions {
  image: string | null;
  /** Design-space box `[width, height]` (scaled automatically). */
  box?: Point2D;
  fit?: string;
  crop?: [number, number, number, number];
}

/** Options for `comp.video(...)`. */
export interface VideoLayerOptions extends BaseLayerOptions {
  /** A clip, or a picture sequence: `smoke_[0001-0120].png`. */
  video: string | null;
  box?: Point2D;
  fit?: string;
  /** The frames a second a picture sequence plays at (30 unless given). */
  frameRate?: number;
  volume?: number;
  cutout?: unknown;
  tracks?: unknown;
}

/** Options for `comp.audio(...)`. */
export interface AudioLayerOptions {
  id: string;
  audio: string;
  volume?: number;
  /** The sounds it comes down under while they are heard: `"voice"` or `"line-1 line-2 12dB"`. */
  duck?: string;
  span?: SpanValue;
  offset?: TimeValue;
  anim?: AnimMap;
  hidden?: boolean;
}

/** Options for `comp.pivot(...)`. */
export interface PivotLayerOptions extends BaseLayerOptions {}

/** Options for `comp.camera(...)`. */
export interface CameraLayerOptions extends BaseLayerOptions {
  /** Design-space camera zoom / focal length in px (scaled automatically). */
  zoom?: number;
  /** Design-space look-at target `[x, y]` (scaled automatically). */
  target?: Point2D;
  targetZ?: number;
  focusDistance?: number;
}

/** Options for `comp.light(...)`. */
export interface LightLayerOptions extends BaseLayerOptions {
  light: LightKind;
  color?: ColorValue;
  intensity?: number;
  radius?: number;
  cone?: number;
  coneFeather?: number;
  falloff?: "none" | "smooth" | "inverse-square";
  target?: Point2D;
  targetZ?: number;
}

/** Options for `comp.sphere(...)`. */
export interface SphereLayerOptions extends BaseLayerOptions {
  /** Design-space sphere radius in px (scaled automatically). */
  radius: number;
  color?: ColorValue;
}

/** Options for `comp.adjust(...)`. */
export interface AdjustLayerOptions extends BaseLayerOptions {
  fx: EffectItem[];
}

/** Options for `comp.imageSequence(...)`. */
export interface ImageSequenceOptions {
  idPrefix: string;
  /** Maps a frame index (after `indexBase`) to an image file path. */
  pattern: (index: number) => string;
  /** Number of source frames available on disk. */
  sourceCount: number;
  /** Number of output frames to populate in the composition. */
  durationFrames: number;
  /** First output frame in this composition (default `0`). */
  startFrame?: number;
  /** Source numbering offset: `0` for `f_0000.png`, `1` for `f_0001.png` (default `0`). */
  indexBase?: 0 | 1;
  /** Playback mode across `durationFrames` (default `"loop"`). */
  mode?: "once" | "loop" | "ping-pong" | "remap";
  box?: Point2D;
  fit?: string;
  at?: string | [AtX, AtY];
  position?: Point2D;
  anchor?: Point2D;
  scale?: number | Point2D;
  opacity?: number;
  parent?: string;
  blend?: BlendMode;
  matte?: string;
  threeD?: boolean;
  z?: number;
  check?: CheckOverrides;
}

/** Options for `scene.comp(...)`. */
export interface CompOptions {
  /** Design-space width in px (defaults to parent scene width). */
  width?: number;
  /** Design-space height in px (defaults to parent scene height). */
  height?: number;
  dur: TimeValue;
  fps?: number;
  bg?: ColorValue;
  shutter?: ShutterSpec;
  slots?: Record<string, unknown>;
}

/** Options for `scene.beat(...)`. */
export interface BeatOptions {
  start: TimeValue;
  dur: TimeValue;
  /** Register a scene label at `start` (default `true`; pass a string to rename). */
  label?: boolean | string;
  /** Root `comp` layer id (default `beat-${id}`). */
  layerId?: string;
  width?: number;
  height?: number;
  bg?: ColorValue;
  shutter?: ShutterSpec;
  in?: BehaviourSpec;
  out?: BehaviourSpec;
  mblur?: boolean;
  threeD?: boolean;
  opacity?: number;
  blend?: BlendMode;
  matte?: string;
  anim?: AnimMap;
  fx?: EffectItem[];
  check?: CheckOverrides;
  overrides?: Record<string, unknown>;
  /** Extra shift added to the beat's `offset` (e.g. negative frame pre-roll). */
  offsetShift?: TimeValue;
}

/** Options for `timeline.beat(...)`. */
export interface TimelineBeatOptions extends Omit<BeatOptions, "start"> {
  /** Frames or seconds of overlap with the previous beat (default `0`). */
  overlap?: TimeValue;
}

/** Result metadata returned by `scene.beat(...)` and `timeline.beat(...)`. */
export interface BeatHandle {
  id: string;
  layerId: string;
  startFrame: number;
  endFrame: number;
  durFrames: number;
}

/** Options for `createScene(...)`. */
export interface SceneOptions {
  /** Design-space canvas width in px (default `1920`). */
  width?: number;
  /** Design-space canvas height in px (default `1080`). */
  height?: number;
  /** Resolution multiplier: `1` for 1080p, `2` for 4K (default `1`). */
  scale?: number;
  /** Frames per second (default `30`, as a scene file that says none). */
  fps?: number;
  /** Total duration; when omitted, derived from the furthest beat end. */
  dur?: TimeValue;
  bg?: ColorValue;
  shutter?: ShutterSpec;
  fonts?: string[];
  presets?: Record<string, PresetBody>;
  styles?: Record<string, Record<string, unknown>>;
  eases?: Record<string, CurveSpec>;
  slots?: Record<string, unknown>;
  roles?: Record<string, unknown>;
  locks?: Record<string, unknown>;
  looks?: Record<string, unknown>;
}

function scaleAtString(raw: string, scaler: Scaler): string {
  if (scaler.scale === 1) return raw;
  return raw
    .trim()
    .split(/\s+/)
    .map((tok) => {
      if (/^-?\d+(?:\.\d+)?$/.test(tok)) {
        return String(scaler.px(Number(tok)));
      }
      return tok;
    })
    .join(" ");
}

function scaleBehaviour(spec: BehaviourSpec, scaler: Scaler): BehaviourSpec {
  if (scaler.scale === 1) return spec;
  return spec.replace(/\b(\d+(?:\.\d+)?)px\b/g, (_m, n) => `${scaler.px(Number(n))}px`);
}

function stripUndefined<T>(value: T): T {
  if (Array.isArray(value)) {
    return value.map((item) => stripUndefined(item)) as unknown as T;
  }
  if (value !== null && typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      if (v !== undefined) {
        out[k] = stripUndefined(v);
      }
    }
    return out as T;
  }
  return value;
}

/**
 * Builder for one composition's layers, labels, and scaled coordinates.
 */
export class CompBuilder {
  readonly name: string;
  readonly scaler: Scaler;
  readonly fps: number;
  protected durValue: TimeValue | undefined;
  protected bgColor: ColorValue | undefined;
  protected shutterSpec: ShutterSpec | undefined;
  protected slotsMap: Record<string, unknown> | undefined;
  protected readonly labelsMap: Record<string, TimeValue> = {};
  protected readonly layerList: LayerDoc[] = [];
  private readonly usedIds = new Set<string>();

  constructor(opts: {
    name: string;
    scaler: Scaler;
    fps: number;
    dur?: TimeValue;
    bg?: ColorValue;
    shutter?: ShutterSpec;
    slots?: Record<string, unknown>;
  }) {
    this.name = opts.name;
    this.scaler = opts.scaler;
    this.fps = opts.fps;
    this.durValue = opts.dur;
    this.bgColor = opts.bg;
    this.shutterSpec = opts.shutter;
    this.slotsMap = opts.slots;
  }

  /** Scales a design-space pixel value using this comp's `Scaler`. */
  px(value: number): number {
    return this.scaler.px(value);
  }

  /** Scales a design-space 2D point `[x, y]`. */
  pt(x: number, y: number): Point2D {
    return this.scaler.pt(x, y);
  }

  /** Formats a scaled `font` shorthand. */
  fontSpec(family: string, sizePx: number, weight?: number | string): string {
    return this.scaler.font(family, sizePx, weight);
  }

  /** Builds a matched `{ span, offset }` pair for a layer starting at `start` for `dur`. */
  localSpan(start: TimeValue, dur: TimeValue) {
    return localSpan(start, dur, this.fps);
  }

  /** Adds a named timeline label to this composition. */
  label(name: string, at: TimeValue): this {
    this.labelsMap[name] = typeof at === "number" ? f(at) : at;
    return this;
  }

  /** Appends a raw `LayerDoc` directly (unmodified) while enforcing unique IDs. */
  layer(doc: LayerDoc): this {
    if (!doc.id || doc.id.trim() === "") {
      throw new Error(`layer id must be non-empty in comp "${this.name}"`);
    }
    if (this.usedIds.has(doc.id)) {
      throw new Error(`duplicate layer id "${doc.id}" in comp "${this.name}"`);
    }
    this.usedIds.add(doc.id);
    this.layerList.push(stripUndefined(doc));
    return this;
  }

  /** Adds a text layer with design-space font size, box, and leading. */
  text(opts: TextLayerOptions): this {
    const family = opts.fontFamily ?? "Inter Variable";
    const fontSize = opts.fontSize ?? 48;
    const font = opts.font ?? this.scaler.font(family, fontSize, opts.weight);

    const style: TextStyle = { ...(opts.style ?? {}) };
    if (opts.align !== undefined) {
      style.align = opts.align;
    }
    if (opts.tracking !== undefined) {
      style.tracking = opts.tracking;
    }
    if (opts.leading === "auto") {
      style.leading = "auto";
    } else if (opts.leading !== undefined) {
      style.leading = this.scaler.px(opts.leading);
    }

    const doc: LayerDoc = {
      ...this.buildBase(opts),
      text: opts.text,
      font,
      fill: opts.fill ?? "#F4F5F7",
      style: Object.keys(style).length > 0 ? style : undefined,
      runs: opts.runs,
      paragraphs: opts.paragraphs,
      box: opts.box ? this.scaler.pt(opts.box[0], opts.box[1]) : undefined,
      fit: opts.fit,
      animate: opts.animate,
    };
    return this.layer(doc);
  }

  /** Adds a rectangle layer with design-space `w`, `h`, and optional `radius`. */
  rect(opts: RectLayerOptions): this {
    const doc: LayerDoc = {
      ...this.buildBase(opts),
      rect: this.scaler.rect(opts.w, opts.h, opts.radius),
      fill: opts.fill,
      extrude: opts.extrude !== undefined ? this.scaler.px(opts.extrude) : undefined,
      bevel: opts.bevel !== undefined ? this.scaler.px(opts.bevel) : undefined,
      "bevel-shape": opts.bevelShape,
      side: opts.side,
    };
    return this.layer(doc);
  }

  /** Adds a vector shapes layer. */
  shapes(opts: ShapesLayerOptions): this {
    const doc: LayerDoc = {
      ...this.buildBase(opts),
      shapes: opts.shapes,
      extrude: opts.extrude !== undefined ? this.scaler.px(opts.extrude) : undefined,
      bevel: opts.bevel !== undefined ? this.scaler.px(opts.bevel) : undefined,
      "bevel-shape": opts.bevelShape,
      side: opts.side,
    };
    return this.layer(doc);
  }

  /** Places a nested composition layer. */
  compLayer(opts: CompLayerOptions): this {
    const doc: LayerDoc = {
      ...this.buildBase(opts),
      comp: opts.comp,
      overrides: opts.overrides,
      volume: opts.volume,
      duck: opts.duck,
    };
    return this.layer(doc);
  }

  /** Adds a still image layer. */
  image(opts: ImageLayerOptions): this {
    const doc: LayerDoc = {
      ...this.buildBase(opts),
      image: opts.image,
      box: opts.box ? this.scaler.pt(opts.box[0], opts.box[1]) : undefined,
      fit: opts.fit,
      crop: opts.crop,
    };
    return this.layer(doc);
  }

  /** Adds a video layer. */
  video(opts: VideoLayerOptions): this {
    const doc: LayerDoc = {
      ...this.buildBase(opts),
      video: opts.video,
      box: opts.box ? this.scaler.pt(opts.box[0], opts.box[1]) : undefined,
      fit: opts.fit,
      "frame-rate": opts.frameRate,
      volume: opts.volume,
      cutout: opts.cutout,
      tracks: opts.tracks,
    };
    return this.layer(doc);
  }

  /** Adds an audio layer. */
  audio(opts: AudioLayerOptions): this {
    return this.layer({
      id: opts.id,
      audio: opts.audio,
      volume: opts.volume,
      duck: opts.duck,
      span: opts.span,
      offset: opts.offset,
      anim: opts.anim,
      hidden: opts.hidden,
    });
  }

  /** Adds a transform pivot (null) layer. */
  pivot(opts: PivotLayerOptions): this {
    return this.layer({
      ...this.buildBase(opts),
      pivot: true,
    });
  }

  /** Adds a 3D camera layer with scaled zoom, position, and target. */
  camera(opts: CameraLayerOptions): this {
    return this.layer({
      ...this.buildBase(opts),
      camera: true,
      zoom: opts.zoom !== undefined ? this.scaler.px(opts.zoom) : undefined,
      target: opts.target ? this.scaler.pt(opts.target[0], opts.target[1]) : undefined,
      "target-z": opts.targetZ !== undefined ? this.scaler.px(opts.targetZ) : undefined,
      "focus-distance":
        opts.focusDistance !== undefined ? this.scaler.px(opts.focusDistance) : undefined,
    });
  }

  /** Adds a 3D light layer (`directional`, `point`, `spot`, or `ambient`). */
  light(opts: LightLayerOptions): this {
    return this.layer({
      ...this.buildBase(opts),
      light: opts.light,
      color: opts.color,
      intensity: opts.intensity,
      radius: opts.radius !== undefined ? this.scaler.px(opts.radius) : undefined,
      cone: opts.cone,
      "cone-feather": opts.coneFeather,
      falloff: opts.falloff,
      target: opts.target ? this.scaler.pt(opts.target[0], opts.target[1]) : undefined,
      "target-z": opts.targetZ !== undefined ? this.scaler.px(opts.targetZ) : undefined,
    });
  }

  /** Adds an analytic shaded 3D sphere layer. */
  sphere(opts: SphereLayerOptions): this {
    return this.layer({
      ...this.buildBase(opts),
      sphere: this.scaler.px(opts.radius),
      color: opts.color,
    });
  }

  /** Adds an adjustment (`adjust: true`) effect layer. */
  adjust(opts: AdjustLayerOptions): this {
    return this.layer({
      ...this.buildBase(opts),
      adjust: true,
      fx: opts.fx,
    });
  }

  /**
   * Expands a numbered image sequence into exact 1-frame spans with handled
   * 0-based/1-based indexing and `once` / `loop` / `ping-pong` / `remap` modes.
   */
  imageSequence(opts: ImageSequenceOptions): this {
    const startFrame = opts.startFrame ?? 0;
    const indexBase = opts.indexBase ?? 0;
    const mode = opts.mode ?? "loop";
    const sourceCount = opts.sourceCount;
    const durationFrames = opts.durationFrames;

    if (sourceCount < 1) {
      throw new RangeError(`imageSequence sourceCount must be >= 1, got ${sourceCount}`);
    }
    if (durationFrames < 1) {
      throw new RangeError(
        `imageSequence durationFrames must be >= 1, got ${durationFrames}`,
      );
    }

    const pingPongPeriod = sourceCount <= 1 ? 1 : 2 * sourceCount - 2;

    for (let i = 0; i < durationFrames; i++) {
      let srcZero: number;
      switch (mode) {
        case "once":
          srcZero = Math.min(i, sourceCount - 1);
          break;
        case "loop":
          srcZero = i % sourceCount;
          break;
        case "ping-pong": {
          const p = i % pingPongPeriod;
          srcZero = p < sourceCount ? p : pingPongPeriod - p;
          break;
        }
        case "remap":
          srcZero =
            durationFrames === 1
              ? 0
              : Math.round((i * (sourceCount - 1)) / (durationFrames - 1));
          break;
      }

      const outFrame = startFrame + i;
      this.image({
        id: `${opts.idPrefix}-${String(i).padStart(4, "0")}`,
        image: opts.pattern(srcZero + indexBase),
        span: span(f(outFrame), f(outFrame + 1)),
        box: opts.box,
        fit: opts.fit,
        at: opts.at,
        position: opts.position,
        anchor: opts.anchor,
        scale: opts.scale,
        opacity: opts.opacity,
        parent: opts.parent,
        blend: opts.blend,
        matte: opts.matte,
        threeD: opts.threeD,
        z: opts.z,
        check: opts.check,
      });
    }
    return this;
  }

  /** Serialises this composition to a plain `CompDoc`. */
  toCompDoc(): CompDoc {
    if (this.durValue === undefined) {
      throw new Error(`comp "${this.name}" has no duration`);
    }
    return stripUndefined<CompDoc>({
      size: this.scaler.sizeSpec,
      fps: this.fps,
      dur: this.durValue,
      bg: this.bgColor,
      shutter: this.shutterSpec,
      labels: Object.keys(this.labelsMap).length > 0 ? { ...this.labelsMap } : undefined,
      slots: this.slotsMap,
      layers: [...this.layerList],
    });
  }

  protected buildBase(opts: BaseLayerOptions): LayerDoc {
    const at =
      opts.at === undefined
        ? undefined
        : Array.isArray(opts.at)
          ? this.scaler.at(opts.at[0], opts.at[1])
          : scaleAtString(opts.at, this.scaler);

    return {
      id: opts.id,
      inherits: opts.inherits,
      at,
      position: opts.position
        ? this.scaler.pt(opts.position[0], opts.position[1])
        : undefined,
      anchor: opts.anchor ? this.scaler.pt(opts.anchor[0], opts.anchor[1]) : undefined,
      scale: opts.scale,
      rotate: opts.rotate,
      opacity: opts.opacity,
      in: opts.in ? scaleBehaviour(opts.in, this.scaler) : undefined,
      out: opts.out ? scaleBehaviour(opts.out, this.scaler) : undefined,
      anim: opts.anim,
      parent: opts.parent,
      span: opts.span,
      offset: opts.offset,
      stretch: opts.stretch,
      remap: opts.remap,
      mask: opts.mask,
      fx: opts.fx,
      finish: opts.finish,
      collapse: opts.collapse,
      hidden: opts.hidden,
      matte: opts.matte,
      blend: opts.blend,
      mblur: opts.mblur,
      "3d": opts.threeD,
      "auto-orient": opts.autoOrient,
      along: opts.along,
      z: opts.z !== undefined ? this.scaler.px(opts.z) : undefined,
      "anchor-z": opts.anchorZ !== undefined ? this.scaler.px(opts.anchorZ) : undefined,
      "scale-z": opts.scaleZ,
      "rotate-x": opts.rotateX,
      "rotate-y": opts.rotateY,
      orient: opts.orient,
      ambient: opts.ambient,
      diffuse: opts.diffuse,
      specular: opts.specular,
      shininess: opts.shininess,
      metal: opts.metal,
      rim: opts.rim,
      "rim-power": opts.rimPower,
      bands: opts.bands,
      "band-softness": opts.bandSoftness,
      check: opts.check,
      "seen-by": opts.seenBy,
      "hidden-from": opts.hiddenFrom,
    };
  }
}

/**
 * Sequential cursor for assembling overlapping beats without manual frame math.
 */
export class TimelineCursor {
  private readonly scene: SceneBuilder;
  private cursorFrame: number;
  private maxEndFrame: number;
  private hasBeats = false;

  constructor(scene: SceneBuilder, startFrame = 0) {
    this.scene = scene;
    this.cursorFrame = startFrame;
    this.maxEndFrame = startFrame;
  }

  /** Current playhead frame where the next non-overlapping beat would start. */
  get currentFrame(): number {
    return this.cursorFrame;
  }

  /** Furthest frame reached across all beats added through this cursor. */
  get totalFrames(): number {
    return this.maxEndFrame;
  }

  /** Advances the cursor forward by `gap` without adding a beat. */
  gap(amount: TimeValue): this {
    this.cursorFrame = roundNum(
      this.cursorFrame + toFrames(amount, this.scene.fps),
      4,
    );
    this.maxEndFrame = Math.max(this.maxEndFrame, this.cursorFrame);
    return this;
  }

  /**
   * Appends the next beat on the timeline, subtracting `overlap` from the
   * previous beat's end so crossfades and whip-glides stay frame-locked.
   */
  beat(
    id: string,
    opts: TimelineBeatOptions,
    build: (beat: CompBuilder, handle: BeatHandle) => void,
  ): BeatHandle {
    const overlapFrames =
      this.hasBeats && opts.overlap !== undefined
        ? toFrames(opts.overlap, this.scene.fps)
        : 0;
    const startFrame = roundNum(Math.max(0, this.cursorFrame - overlapFrames), 4);
    const { overlap: _ignored, ...beatOpts } = opts;
    const handle = this.scene.beat(
      id,
      { ...beatOpts, start: f(startFrame) },
      build,
    );
    this.cursorFrame = handle.endFrame;
    this.maxEndFrame = Math.max(this.maxEndFrame, handle.endFrame);
    this.hasBeats = true;
    return handle;
  }
}

/**
 * Root scene builder emitting a complete, valid `SceneDoc` (`nakkash: 1`).
 */
export class SceneBuilder extends CompBuilder {
  private readonly compsMap: Record<string, CompDoc> = {};
  private readonly presetsMap: Record<string, PresetBody> = {};
  private readonly stylesMap: Record<string, Record<string, unknown>> = {};
  private readonly easesMap: Record<string, CurveSpec> = {};
  private readonly fontsList: string[] = [];
  private rolesMap: Record<string, unknown> | undefined;
  private locksMap: Record<string, unknown> | undefined;
  private looksMap: Record<string, unknown> | undefined;
  private autoDurFrames = 0;

  constructor(opts: SceneOptions = {}) {
    const width = opts.width ?? 1920;
    const height = opts.height ?? 1080;
    const scale = opts.scale ?? 1;
    const fps = opts.fps ?? DEFAULT_FPS;
    super({
      name: "root",
      scaler: new Scaler(scale, width, height),
      fps,
      dur: opts.dur,
      bg: opts.bg ?? "#090A0B",
      shutter: opts.shutter,
      slots: opts.slots,
    });
    if (opts.fonts) this.fontsList.push(...opts.fonts);
    if (opts.presets) Object.assign(this.presetsMap, opts.presets);
    if (opts.styles) Object.assign(this.stylesMap, opts.styles);
    if (opts.eases) Object.assign(this.easesMap, opts.eases);
    this.rolesMap = opts.roles;
    this.locksMap = opts.locks;
    this.looksMap = opts.looks;
  }

  /** Registers additional font files or folders relative to the scene file. */
  fontPaths(...paths: string[]): this {
    this.fontsList.push(...paths);
    return this;
  }

  /** Adds a reusable custom entrance/exit preset. */
  preset(name: string, body: PresetBody): this {
    this.presetsMap[name] = body;
    return this;
  }

  /** Adds a reusable layer style for `"inherits"`. */
  style(name: string, spec: Record<string, unknown>): this {
    this.stylesMap[name] = spec;
    return this;
  }

  /** Adds a named easing alias. */
  ease(name: string, curve: CurveSpec): this {
    this.easesMap[name] = curve;
    return this;
  }

  /** Defines a reusable composition under `scene.comps[id]`. */
  comp(
    id: string,
    opts: CompOptions,
    build: (comp: CompBuilder) => void,
  ): string {
    if (this.compsMap[id]) {
      throw new Error(`duplicate comp id "${id}"`);
    }
    const compScaler = this.scaler.forComp(
      opts.width ?? this.scaler.designWidth,
      opts.height ?? this.scaler.designHeight,
    );
    const builder = new CompBuilder({
      name: id,
      scaler: compScaler,
      fps: opts.fps ?? this.fps,
      dur: opts.dur,
      bg: opts.bg,
      shutter: opts.shutter,
      slots: opts.slots,
    });
    build(builder);
    this.compsMap[id] = builder.toCompDoc();
    return id;
  }

  /**
   * Creates a dedicated beat composition (`dur` long, local time `0..dur`) and
   * mounts it on the root timeline at `[start, start + dur)` with matching `offset`.
   */
  beat(
    id: string,
    opts: BeatOptions,
    build: (beat: CompBuilder, handle: BeatHandle) => void,
  ): BeatHandle {
    const startFrame = toFrames(opts.start, this.fps);
    const durFrames = toFrames(opts.dur, this.fps);
    if (durFrames <= 0) {
      throw new RangeError(`beat "${id}" duration must be positive, got ${durFrames}f`);
    }
    const endFrame = roundNum(startFrame + durFrames, 4);
    const layerId = opts.layerId ?? `beat-${id}`;
    const handle: BeatHandle = {
      id,
      layerId,
      startFrame,
      endFrame,
      durFrames,
    };

    if (opts.label !== false) {
      const labelName = typeof opts.label === "string" ? opts.label : id;
      this.label(labelName, f(startFrame));
    }

    this.comp(
      id,
      {
        width: opts.width,
        height: opts.height,
        dur: f(durFrames),
        bg: opts.bg,
        shutter: opts.shutter,
      },
      (comp) => build(comp, handle),
    );

    const shiftFrames =
      opts.offsetShift !== undefined ? toFrames(opts.offsetShift, this.fps) : 0;
    const offsetFrame = roundNum(startFrame + shiftFrames, 4);

    this.compLayer({
      id: layerId,
      comp: id,
      span: span(f(startFrame), f(endFrame)),
      offset: f(offsetFrame),
      in: opts.in,
      out: opts.out,
      mblur: opts.mblur,
      threeD: opts.threeD,
      opacity: opts.opacity,
      blend: opts.blend,
      matte: opts.matte,
      anim: opts.anim,
      fx: opts.fx,
      check: opts.check,
      overrides: opts.overrides,
    });

    this.autoDurFrames = Math.max(this.autoDurFrames, endFrame);
    return handle;
  }

  /** Creates a sequential timeline cursor starting at `start` (default frame 0). */
  timeline(start: TimeValue = 0): TimelineCursor {
    return new TimelineCursor(this, toFrames(start, this.fps));
  }

  /** Serialises the entire scene to a plain `SceneDoc`. */
  toJSON(): SceneDoc {
    const dur: TimeValue =
      this.durValue ??
      (this.autoDurFrames > 0 ? f(this.autoDurFrames) : f(this.fps));

    return stripUndefined<SceneDoc>({
      nakkash: 1,
      size: this.scaler.sizeSpec,
      fps: this.fps,
      dur,
      bg: this.bgColor,
      shutter: this.shutterSpec,
      labels:
        Object.keys(this.labelsMap).length > 0 ? { ...this.labelsMap } : undefined,
      presets:
        Object.keys(this.presetsMap).length > 0 ? { ...this.presetsMap } : undefined,
      styles:
        Object.keys(this.stylesMap).length > 0 ? { ...this.stylesMap } : undefined,
      eases: Object.keys(this.easesMap).length > 0 ? { ...this.easesMap } : undefined,
      fonts: this.fontsList.length > 0 ? [...this.fontsList] : undefined,
      slots: this.slotsMap,
      roles: this.rolesMap,
      locks: this.locksMap,
      looks: this.looksMap,
      comps: Object.keys(this.compsMap).length > 0 ? { ...this.compsMap } : undefined,
      layers: [...this.layerList],
    });
  }

  /** Serialises the scene to deterministic JSON text. */
  serialize(pretty = false): string {
    return `${JSON.stringify(this.toJSON(), null, pretty ? 2 : undefined)}\n`;
  }
}

/** Creates a new type-safe, resolution-parametric nakkash scene builder. */
export function createScene(opts: SceneOptions = {}): SceneBuilder {
  return new SceneBuilder(opts);
}
