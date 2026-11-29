/**
 * The pages generated from code, so they cannot drift from it:
 *
 * - the command line reference, from the `nakkash` command tree, which a
 *   unit test of `nakkash-cli` writes as a snapshot
 *   (`crates/nakkash-cli/tests/unit/reference.rs`);
 * - the scene catalogue, from the scene format's own tables: keys,
 *   property registries, item kinds, style keys, blend modes, curves and
 *   presets, which a test of `nakkash-format` writes as a snapshot
 *   (`crates/nakkash-format/tests/reference.rs`).
 *
 * Both snapshots are committed, so the site builds without a Rust
 * toolchain, and CI fails when a snapshot is not what the code gives.
 */
import { readFileSync, readdirSync } from "node:fs";
import { posix } from "node:path";
import type { Doc } from "./docs";
import type { Heading } from "./markdown";
import { md } from "./markdown";
import { abs, editUrl, sourceUrl } from "./repo";

export const SNAPSHOTS = {
  cli: {
    // One per platform (`@linux`, `@macos`): see `readCli`.
    snapshot:
      "crates/nakkash-cli/tests/unit/snapshots/nakkash__reference__the_cli_reference@linux.snap",
    test: "crates/nakkash-cli/tests/unit/reference.rs",
    route: "/docs/reference/cli/",
  },
  "scene-catalogue": {
    snapshot:
      "crates/nakkash-format/tests/snapshots/reference__the_scene_catalogue.snap",
    test: "crates/nakkash-format/tests/reference.rs",
    route: "/docs/reference/scene-catalogue/",
  },
} as const;

export type GeneratedKey = keyof typeof SNAPSHOTS;

/** A snapshot's value: the text after its header, parsed as JSON. */
export function readSnapshot<T>(path: string): T {
  const text = readFileSync(abs(path), "utf8");
  const body = text.replace(/^---\n[\s\S]*?\n---\n/, "");
  return JSON.parse(body) as T;
}

export function generatedPages(): { key: GeneratedKey; route: string }[] {
  return (Object.keys(SNAPSHOTS) as GeneratedKey[]).map((key) => ({
    key,
    route: SNAPSHOTS[key].route,
  }));
}

const esc = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const code = (s: string) => `<code>${esc(s)}</code>`;
/**
 * Help text ends its sentences with a full stop; the command tree drops
 * the last one of a one-line help, as terminals show it.
 */
const sentence = (s: string) => (/[.!?:)`]$/.test(s.trim()) ? s : `${s.trim()}.`);
/** Help text, which uses backticks for code, as inline HTML. */
const inline = (s: string | null | undefined) => (s ? md.renderInline(sentence(s)) : "");
/** Help text that may hold paragraphs. */
const block = (s: string | null | undefined) => (s ? md.render(sentence(s)) : "");

function generatedNote(key: GeneratedKey, what: string): string {
  const s = SNAPSHOTS[key];
  const snapshot =
    key === "cli"
      ? `the snapshots in <a href="${sourceUrl(posix.dirname(s.snapshot))}">${code(posix.dirname(s.snapshot))}</a>, one per platform,`
      : `the snapshot <a href="${sourceUrl(s.snapshot)}">${code(posix.basename(s.snapshot))}</a>,`;
  return `<p class="generated-note">Generated from ${what}. The page is rendered from ${snapshot} which <a href="${sourceUrl(s.test)}">${code(s.test)}</a> writes and CI keeps current.</p>`;
}

/* ------------------------------------------------------------------ CLI */

type CliArg = {
  id: string;
  long: string | null;
  short: string | null;
  value_names: string[];
  positional: boolean;
  takes_value: boolean;
  repeatable: boolean;
  required: boolean;
  global: boolean;
  defaults: string[];
  possible_values: { name: string; help: string | null; platforms?: string[] }[];
  conflicts_with: string[];
  help: string | null;
  long_help: string | null;
};

type CliCommand = {
  name: string;
  path: string;
  usage: string;
  about: string | null;
  long_about: string | null;
  args: CliArg[];
  commands: CliCommand[];
};

function argName(arg: CliArg): string {
  const value = arg.value_names.length
    ? arg.value_names.map((v) => `<${v}>`).join(" ")
    : `<${arg.id.toUpperCase()}>`;
  if (arg.positional) return arg.repeatable ? `${value}...` : value;
  const flags = [arg.short && `-${arg.short}`, arg.long && `--${arg.long}`]
    .filter(Boolean)
    .join(", ");
  return arg.takes_value ? `${flags} ${value}` : flags;
}

function argRow(arg: CliArg, all: CliArg[]): string {
  const marks: string[] = [];
  if (arg.required) marks.push('<span class="mark">required</span>');
  if (arg.repeatable && !arg.positional) {
    marks.push('<span class="mark">repeatable</span>');
  }
  const details: string[] = [];
  // A flag's default, `false`, says nothing.
  if (arg.defaults.length && arg.takes_value) {
    details.push(`Default: ${arg.defaults.map(code).join(", ")}.`);
  }
  if (arg.possible_values.length) {
    const withHelp = arg.possible_values.some((v) => v.help);
    details.push(
      withHelp
        ? `<ul class="values">${arg.possible_values
            .map((v) => `<li>${code(v.name)}${only(v)}${v.help ? `: ${inline(v.help)}` : ""}</li>`)
            .join("")}</ul>`
        : `One of ${arg.possible_values.map((v) => `${code(v.name)}${only(v)}`).join(", ")}.`,
    );
  }
  if (arg.conflicts_with.length) {
    const names = arg.conflicts_with.map((id) => {
      const other = all.find((a) => a.id === id);
      return code(other?.long ? `--${other.long}` : id);
    });
    details.push(`Not with ${names.join(", ")}.`);
  }
  return `<tr><td class="arg"><code>${esc(argName(arg))}</code>${marks.join("")}</td><td>${block(arg.long_help ?? arg.help)}${details.map((d) => (d.startsWith("<ul") ? d : `<p>${d}</p>`)).join("")}</td></tr>`;
}

const PLATFORM: Record<string, string> = { linux: "Linux", macos: "macOS", windows: "Windows" };

/** A mark on a value that only some platforms' builds take. */
function only(value: { platforms?: string[] }): string {
  if (!value.platforms) return "";
  const names = value.platforms.map((p) => PLATFORM[p] ?? p).join(", ");
  return ` <span class="mark">${esc(names)} only</span>`;
}

/**
 * The command tree of every platform with a snapshot, merged: the tree is
 * the same, but a value list may hold values only some platforms' builds
 * have, which are marked with them.
 */
function readCli(): { root: CliCommand; platforms: string[] } {
  const dir = posix.dirname(SNAPSHOTS.cli.snapshot);
  const found = readdirSync(abs(dir))
    .map((f) => /^nakkash__reference__the_cli_reference@(\w+)\.snap$/.exec(f))
    .filter((m): m is RegExpExecArray => m !== null)
    .map((m) => ({ platform: m[1], root: readSnapshot<CliCommand>(`${dir}/${m[0]}`) }))
    .sort((a, b) => a.platform.localeCompare(b.platform));
  const base = found.find((f) => f.platform === "linux") ?? found[0];
  if (!base) throw new Error(`${dir}: no command line snapshot`);
  // Only the allowed values may differ between platforms: a command, an
  // argument or a help text that one platform's build lacks would be
  // shown for every platform, so it fails the build instead.
  const shape = (root: CliCommand) =>
    JSON.stringify(root, (key, value) => (key === "possible_values" ? undefined : value));
  for (const other of found) {
    if (shape(other.root) !== shape(base.root)) {
      throw new Error(
        `${dir}: the ${other.platform} and ${base.platform} command trees differ in more than their allowed values; the reference can only mark platform-only values`,
      );
    }
  }
  const merge = (command: CliCommand, others: { platform: string; root: CliCommand }[]) => {
    for (const arg of command.args) {
      const lists = others.map((o) => ({
        platform: o.platform,
        names: new Set(o.root.args.find((a) => a.id === arg.id)?.possible_values.map((v) => v.name) ?? []),
        values: o.root.args.find((a) => a.id === arg.id)?.possible_values ?? [],
      }));
      const all = new Map<string, CliArg["possible_values"][number]>();
      for (const list of lists) for (const v of list.values) if (!all.has(v.name)) all.set(v.name, { ...v });
      for (const v of all.values()) {
        const has = lists.filter((l) => l.names.has(v.name)).map((l) => l.platform);
        if (has.length < lists.length) v.platforms = has;
      }
      arg.possible_values = [...all.values()];
    }
    for (const sub of command.commands) {
      merge(
        sub,
        others.map((o) => ({
          platform: o.platform,
          root: o.root.commands.find((c) => c.name === sub.name) ?? sub,
        })),
      );
    }
  };
  merge(base.root, found);
  return { root: base.root, platforms: found.map((f) => f.platform) };
}

function argTable(args: CliArg[]): string {
  if (!args.length) return "";
  return `<div class="table-wrap"><table class="args"><thead><tr><th>Argument</th><th>What it does</th></tr></thead><tbody>${args.map((a) => argRow(a, args)).join("")}</tbody></table></div>`;
}

function cliCommand(command: CliCommand, toc: Heading[], depth: number): string {
  const id = command.path.replace(/^nakkash\s*/, "").replace(/\s+/g, "-");
  const level = Math.min(depth + 2, 4);
  if (command.commands.length === 0 || command.args.length > 0) {
    toc.push({ level: Math.min(level, 3), id, text: command.path });
  }
  const usage = command.usage.replace(/^Usage:\s*/, "");
  let html = `<h${level} id="${id}"><code>${esc(command.path)}</code><a class="anchor" href="#${id}" aria-label="Link to this section"></a></h${level}>`;
  html += block(command.long_about ?? command.about);
  html += `<pre class="shiki plain usage"><code>${esc(usage)}</code></pre>`;
  html += argTable(command.args);
  for (const sub of command.commands) html += cliCommand(sub, toc, depth + 1);
  return html;
}

function cliPage(): Omit<Doc, "path"> {
  const { root, platforms } = readCli();
  const toc: Heading[] = [{ level: 2, id: "global-options", text: "Global options" }];
  let html = generatedNote(
    "cli",
    `the command tree of the <code>nakkash</code> binary, as built for ${platforms.map((p) => PLATFORM[p] ?? p).join(" and ")}`,
  );
  html += block(
    "Every command reads a scene file (or a project, a manifest, a folder) and prints to stdout; failures, logs and timings go to stderr. A command exits 0 when it succeeds, 1 when a check found an error, and 2 when the file, the time or the edit line is unusable. Run `nakkash <command> --help` for the same text in a terminal.",
  );
  html += `<h2 id="global-options">Global options<a class="anchor" href="#global-options" aria-label="Link to this section"></a></h2>`;
  html += block("These go before or after any command.");
  html += argTable(root.args);
  html += `<h2 id="commands">Commands<a class="anchor" href="#commands" aria-label="Link to this section"></a></h2>`;
  html += `<div class="table-wrap"><table><thead><tr><th>Command</th><th>What it does</th></tr></thead><tbody>${root.commands
    .map((c) => `<tr><td><a href="#${c.name}"><code>${esc(c.name)}</code></a></td><td>${inline(c.about)}</td></tr>`)
    .join("")}</tbody></table></div>`;
  for (const command of root.commands) html += cliCommand(command, toc, 0);
  html += `<h2 id="learned-models">Learned models<a class="anchor" href="#learned-models" aria-label="Link to this section"></a></h2>`;
  html += block(
    "`nakkash ml` fetches and checks learned models, then previews and bakes what a scene asks of them ([D80](/docs/design/decisions/#d80-learned-models-run-in-a-bake-never-in-a-render)). It is built only with the CLI's `ml` feature, which the default build leaves off, so it is not in this reference: build with `cargo build --release -p nakkash-cli --features ml` and run `nakkash ml --help`.",
  );
  toc.push({ level: 2, id: "learned-models", text: "Learned models" });
  return {
    route: SNAPSHOTS.cli.route,
    title: "Command line",
    description:
      "Every nakkash command, option and value, generated from the command tree of the nakkash binary.",
    toc,
    ids: new Set(toc.map((h) => h.id)),
    html,
    editUrl: editUrl("crates/nakkash-cli/src/main.rs"),
    sourceUrl: sourceUrl("crates/nakkash-cli/src/main.rs"),
    search: true,
    status: "Generated",
  };
}

/* ------------------------------------------------------------ catalogue */

type Property = {
  name: string;
  type: string;
  rest: { value?: string; rule?: string };
  components: string[];
  range: [number | null, number | null] | null;
  broadcast: boolean;
  spatial: boolean;
  doc: string;
};

type Setting = { name: string; choices: string[]; default: string; doc: string };

type Kind = {
  name: string;
  role: string;
  doc: string;
  primary: { items?: string[]; property?: string; setting?: string };
  properties: Property[];
  settings: Setting[];
  input: { key: string; reads: string } | null;
  outline: string | null;
  pivots: string | null;
  timed: boolean;
};

type Catalogue = {
  scene_keys: string[];
  comp_keys: string[];
  layer_keys: string[];
  layer_properties: Property[];
  shapes: Kind[];
  effects: Kind[];
  masks: Kind[];
  finishes: Kind[];
  animators: Kind[];
  selectors: Kind[];
  parts: Kind[];
  stops: Kind[];
  style_keys: { name: string; form: string; doc: string; on_layer: boolean }[];
  blend_modes: string[];
  curves: { name: string; curve: string }[];
  curve_families: string[];
  curve_shapes: string[];
  presets: string[];
};

/** Where a property rests when the scene leaves it out, by rule. */
const REST_RULES: Record<string, string> = {
  at: "where the layer's `at` puts it",
  "box-centre": "the centre of the layer's box",
  zoom: "the default camera's zoom: a 50 mm lens on 36 mm film, `width · 50/36`",
  depth: "0; on a camera, minus its zoom",
  "own-time": "the layer's own time",
};

function range(r: Property["range"]): string {
  if (!r) return "";
  const [lo, hi] = r;
  if (lo !== null && hi !== null) return `${lo} to ${hi}`;
  if (lo !== null) return `≥ ${lo}`;
  if (hi !== null) return `≤ ${hi}`;
  return "";
}

function propertyTable(props: Property[]): string {
  if (!props.length) return "";
  const rows = props
    .map((p) => {
      const rest = p.rest.value !== undefined ? code(p.rest.value) : inline(REST_RULES[p.rest.rule!] ?? p.rest.rule!);
      const notes: string[] = [];
      if (p.components.length) notes.push(`Components: ${p.components.map(code).join(", ")}.`);
      if (p.broadcast) notes.push("A lone number sets every component.");
      if (p.spatial) notes.push("Moves along a path in space.");
      return `<tr><td><code>${esc(p.name)}</code></td><td>${esc(p.type)}</td><td>${rest}</td><td>${esc(range(p.range))}</td><td>${inline(p.doc)}${notes.length ? `<br><span class="note">${notes.join(" ")}</span>` : ""}</td></tr>`;
    })
    .join("");
  return `<div class="table-wrap"><table class="props"><thead><tr><th>Property</th><th>Type</th><th>Default</th><th>Range</th><th>Meaning</th></tr></thead><tbody>${rows}</tbody></table></div>`;
}

function settingTable(settings: Setting[]): string {
  if (!settings.length) return "";
  const rows = settings
    .map(
      (s) =>
        `<tr><td><code>${esc(s.name)}</code></td><td>${s.choices
          .map((c) => (c === s.default ? `<strong>${code(c)}</strong>` : code(c)))
          .join(" ")}</td><td>${inline(s.doc)}</td></tr>`,
    )
    .join("");
  return `<div class="table-wrap"><table class="settings"><thead><tr><th>Setting</th><th>Choices (default in bold)</th><th>Meaning</th></tr></thead><tbody>${rows}</tbody></table></div>`;
}

const ROLE: Record<string, string> = {
  group: "group",
  geometry: "geometry",
  paint: "paint",
  modifier: "modifier",
  repeater: "repeater",
  effect: "effect",
  animator: "text animator",
  selector: "selector",
  mask: "mask",
  stop: "gradient stop",
  under: "finish, under the layer",
  over: "finish, over the layer",
};

function kindSection(prefix: string, kind: Kind): string {
  const id = `${prefix}-${kind.name}`;
  let html = `<h3 id="${id}"><code>${esc(kind.name)}</code><a class="anchor" href="#${id}" aria-label="Link to this section"></a></h3>`;
  html += `<p><span class="mark">${esc(ROLE[kind.role] ?? kind.role)}</span>${kind.timed ? '<span class="mark">changes with time on its own</span>' : ""} ${inline(kind.doc)}</p>`;
  const facts: string[] = [];
  if (kind.primary.property) facts.push(`The ${code(kind.name)} key holds its ${code(kind.primary.property)}.`);
  if (kind.primary.setting) facts.push(`The ${code(kind.name)} key holds its ${code(kind.primary.setting)} setting.`);
  if (kind.primary.items) facts.push(`The ${code(kind.name)} key holds a list of ${kind.primary.items.map(code).join(", ")} items.`);
  if (kind.input) facts.push(`${code(kind.input.key)} names the layer it reads (${esc(kind.input.reads)}).`);
  if (kind.outline) facts.push(`${code(kind.outline)} names a mask whose outline it follows.`);
  if (kind.pivots) facts.push(`${code(kind.pivots)} names the layers its corners rest on.`);
  if (facts.length) html += `<p>${facts.join(" ")}</p>`;
  html += propertyTable(kind.properties);
  html += settingTable(kind.settings);
  return html;
}

function kindGroup(
  toc: Heading[],
  id: string,
  title: string,
  lead: string,
  prefix: string,
  kinds: Kind[],
): string {
  toc.push({ level: 2, id, text: title });
  let html = `<h2 id="${id}">${esc(title)}<a class="anchor" href="#${id}" aria-label="Link to this section"></a></h2>`;
  html += block(lead);
  html += `<p class="kind-index">${kinds.map((k) => `<a href="#${prefix}-${k.name}"><code>${esc(k.name)}</code></a>`).join(" ")}</p>`;
  for (const kind of kinds) html += kindSection(prefix, kind);
  return html;
}

function h2(toc: Heading[], id: string, title: string): string {
  toc.push({ level: 2, id, text: title });
  return `<h2 id="${id}">${esc(title)}<a class="anchor" href="#${id}" aria-label="Link to this section"></a></h2>`;
}

function cataloguePage(): Omit<Doc, "path"> {
  const c = readSnapshot<Catalogue>(SNAPSHOTS["scene-catalogue"].snapshot);
  const toc: Heading[] = [];
  const sf = "/docs/design/scene-format/";
  let html = generatedNote("scene-catalogue", "the scene format's own tables in <code>nakkash-format</code>");
  html += block(
    `Every key, property, item kind and named value a scene may use, with its type, default and meaning. The [scene format](${sf}) explains how they fit together; this page lists them. A scene may leave out any value at its default.`,
  );

  html += h2(toc, "keys", "Keys");
  html += `<p>At the top of a scene:</p><p class="keys">${c.scene_keys.map(code).join(" ")}</p>`;
  html += `<p>On a composition in <code>comps</code>:</p><p class="keys">${c.comp_keys.map(code).join(" ")}</p>`;
  html += `<p>On a layer, besides its <a href="#layer-properties">properties</a>, each of which is also a layer key holding its resting value:</p><p class="keys">${c.layer_keys.map(code).join(" ")}</p>`;

  html += h2(toc, "layer-properties", "Layer properties");
  html += block("A layer's animatable properties: its transform, opacity, depth, camera and time. Each can rest at a value set on the layer, or be animated.");
  html += propertyTable(c.layer_properties);

  html += kindGroup(toc, "shapes", "Shapes", `What a shape layer's \`shapes\` list holds: groups, outlines, paints, modifiers and repeaters. Each item is an object whose kind's name is a key, such as \`{"rect":[300,100],"round":12}\`.`, "shape", c.shapes);
  html += kindGroup(toc, "effects", "Effects", "What a layer's `fx` list holds, applied in order to what the layer draws.", "effect", c.effects);
  html += kindGroup(toc, "masks", "Masks", "What a layer's `mask` list holds.", "mask", c.masks);
  html += kindGroup(toc, "finishes", "Finishes", "What a layer's `finish` list holds: drawn where the layer lands, after its masks, effects and transform.", "finish", c.finishes);
  html += kindGroup(toc, "text-animators", "Text animators", "What a text layer's `animate` list holds.", "animator", c.animators);
  html += kindGroup(toc, "selectors", "Text selectors", "What an animator's selectors are.", "selector", [...c.selectors, ...c.parts]);
  html += kindGroup(toc, "stops", "Gradient stops", "One colour of a gradient paint.", "stop", c.stops);

  html += h2(toc, "text-style-keys", "Text style keys");
  html += block("The keys of a text layer's `style`, and of its `runs` and `paragraphs`. A key marked *layer* is set on the layer itself, never in a style; runs may still change it.");
  html += `<div class="table-wrap"><table><thead><tr><th>Key</th><th>Form</th><th>Meaning</th></tr></thead><tbody>${c.style_keys
    .map((k) => `<tr><td><code>${esc(k.name)}</code>${k.on_layer ? '<span class="mark">layer</span>' : ""}</td><td>${inline(k.form)}</td><td>${inline(k.doc)}</td></tr>`)
    .join("")}</tbody></table></div>`;

  html += h2(toc, "blend-modes", "Blend modes");
  html += `<p>The values of a layer's <code>blend</code>:</p><p class="keys">${c.blend_modes.map(code).join(" ")}</p>`;

  html += h2(toc, "curves", "Curves");
  html += block(`The named curves, and the families and shapes that combine into names such as \`in-out-cubic\`. See [curves](${sf}#curves) for how they are written.`);
  html += `<div class="table-wrap"><table><thead><tr><th>Name</th><th>Curve</th></tr></thead><tbody>${c.curves
    .map((x) => `<tr><td><code>${esc(x.name)}</code></td><td><code>${esc(x.curve)}</code></td></tr>`)
    .join("")}</tbody></table></div>`;
  html += `<p>Families: ${c.curve_families.map(code).join(" ")}</p><p>Shapes: ${c.curve_shapes.map(code).join(" ")}</p>`;

  html += h2(toc, "presets", "Presets");
  html += block(`The built-in presets an \`in\` or \`out\` behaviour names. See [presets](${sf}#presets).`);
  html += `<p class="keys">${c.presets.map(code).join(" ")}</p>`;

  return {
    route: SNAPSHOTS["scene-catalogue"].route,
    title: "Scene catalogue",
    description:
      "Every key, property, shape, effect, mask, finish, text animator, style key, blend mode, curve and preset a nakkash scene may use, generated from the format's own tables.",
    toc,
    ids: new Set(toc.map((h) => h.id)),
    html,
    editUrl: editUrl("crates/nakkash-format/src/item.rs"),
    sourceUrl: sourceUrl("crates/nakkash-format/src/item.rs"),
    search: true,
    status: "Generated",
  };
}

/** The generated pages, as documents. */
export function generatedDocs(): Doc[] {
  return [
    { ...cliPage(), path: SNAPSHOTS.cli.snapshot },
    { ...cataloguePage(), path: SNAPSHOTS["scene-catalogue"].snapshot },
  ];
}
