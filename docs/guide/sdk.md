Status: Accepted · 2026-12-26

# Films in TypeScript

`@nakkash/sdk` writes a scene from a TypeScript file, then checks and renders it with the `nakkash` binary. Use it when a film has several beats, comes in more than one size, or is made many times from data. For a single scene, [a JSON file](first-render.md) is shorter.

## Install

You need [`nakkash`](install.md) on your `PATH`, and Bun, or Node 22.18 or newer, which run a TypeScript file as it is.

```sh
mkdir my-film && cd my-film
npm init -y && npm pkg set type=module
npm install @nakkash/sdk   # or: bun add @nakkash/sdk
```

The package has no dependencies. If `nakkash` is somewhere else, give its path in `NAKKASH_BIN`.

## Write a film

Save this as `film.ts`:

```ts
import { createScene, runCli } from "@nakkash/sdk";

function film(scale: number) {
  const scene = createScene({
    width: 1920,
    height: 1080,
    scale,
    fps: 30,
    bg: "#0B0D12",
  });
  const timeline = scene.timeline();

  timeline.beat("open", { dur: "2s" }, (beat) => {
    beat.text({
      id: "headline",
      text: "Hello, nakkash.",
      fontSize: 120,
      weight: 700,
      at: ["center", 540],
      align: "center",
      in: "fade-up 36px 12f out-expo",
    });
  });

  timeline.beat("close", { dur: "2s" }, (beat) => {
    beat.text({
      id: "line",
      text: "Written in TypeScript.",
      fontSize: 64,
      weight: 500,
      at: ["center", 540],
      align: "center",
      in: "fade-up 24px 12f out-expo",
    });
  });

  return scene;
}

process.exit(runCli(({ scale }) => film(scale)));
```

A film is made of beats. Each beat is a composition of its own, whose time starts at 0, and the timeline puts one after the other and works out the film's length. The last line gives the file its command line.

## Check, look, render

```sh
node film.ts                  # check
node film.ts --verify         # check, and draw a sheet
node film.ts --out film.mp4   # check, and render
```

With Bun, write `bun film.ts`. `--verify` prints:

```text
OK 17
sheet: …/verify-sheet.png (4 tiles, frames: 18,45,78,105, 9ms)
```

The sheet is one picture with frames from each beat, labelled with their time and beat, so one look shows the whole film. What is broken is one line each. What was measured is counted, and `--measure` lists it. With the headline at 420 px, `node film.ts --measure` prints this, on one line:

```text
M unsafe beat-open/headline 1-59f +96px;
  edit: beat-open/headline scale=0.54
```

The headline runs past the safe area. If that is not what you want, make the change in `film.ts`, on the layer `headline` of the beat `open`: the scene is written anew on every run. The rules are in [Edits and checks](../design/edits-and-checks.md#checks). An error stops a render, and a warning does not.

| To | Add |
|---|---|
| work on one beat, small and quick | `--beat close --fast --render-scale 0.5 --out close.mp4` |
| look at frames you choose | `--sheet 18,45,78 --out sheet.png` |
| look at every cut: the frames just before and after it | `--cuts` |
| draw one frame | `--frame 45 --out frame.png` |
| see which of the sheet's frames changed since the last run | `--verify --state .state.json` |
| get the result as JSON, for a program or an agent | `--verify --json` |
| keep the scene as a file | `--write scene.json --pretty` |

`node film.ts --help` lists the rest.

## Place things by their size

A button is as wide as its words. `arrange` measures them, in the font that draws them, and says where each thing stands; you add no numbers by hand, and a longer translation moves the rest ([D494](../design/decisions/D494-the-sdk-measures-words-and-arranges-boxes.md)):

```ts
import { arrange, box, column, row, stack, words } from "@nakkash/sdk";

const at = arrange(
  column({ id: "card", padding: [56, 48], gap: 28, align: "start" }, [
    row({ gap: 24 }, [
      box("logo", 72, 72),
      words("name", "Tomorrow", { fontSize: 64, weight: 700 }),
    ]),
    words("body", "Your parcel leaves at nine and is with you before lunch.", {
      fontSize: 40,
      maxWidth: 620,
    }),
    stack({ id: "button", padding: [36, 18] }, [
      words("cta", "Send it", { fontSize: 36, weight: 700 }),
    ]),
  ]),
  { at: [960, 540] },
);

// in a beat
beat.rect({ ...at("card"), radius: 36, fill: "#F6F8FA" });
beat.rect({ ...at("logo"), radius: 20, fill: "#FF6A3D" });
beat.text({ ...at("name"), fill: "#16324A" });
beat.text({ ...at("body"), fill: "#4A6478" });
beat.rect({ ...at("button"), radius: 36, fill: "#FF6A3D" });
beat.text({ ...at("cta"), fill: "#FFFFFF" });
```

`row`, `column` and `stack` (one thing on another) hold each other and take `gap`, `padding`, `align` and `justify`; with a fixed `w` or `h`, what has a `grow` takes the room left over. Each result has its edges `x`, `y`, `w`, `h` and its middle, `position`, so anything else can be placed by it. For a font of your own, pass the scene's list: `{ at: [960, 540], fonts: ["scene.fonts.lock"] }`.

`fitText(lines, { w: 1150 })` gives the largest size at which every line fits, such as one headline in five languages, and `measureText` the size of each.

## Join two beats

`overlap` starts a beat before the last one ends. Here the first leaves at the top while the second pushes in from below, for the same 12 frames:

```ts
const push = "push-up 12f in-out-cubic";

timeline.beat(
  "open",
  { dur: "2s", out: push, mblur: true },
  (beat) => {
    beat.text({
      id: "headline",
      text: "Hello, nakkash.",
      fontSize: 120,
      weight: 700,
      at: "center center",
      align: "center",
    });
  },
);

timeline.beat(
  "close",
  { dur: "2s", overlap: "12f", in: push, mblur: true },
  (beat) => {
    beat.text({
      id: "line",
      text: "Written in TypeScript.",
      fontSize: 64,
      weight: 500,
      at: "center center",
      align: "center",
    });
    beat.rect({
      id: "bar",
      w: 240,
      h: 6,
      radius: 3,
      fill: "#7FB2E8",
      at: ["center", 640],
      anim: {
        y: [[14, beat.px(680), "out-expo"], [30, beat.px(640)]],
        opacity: [[14, 0], [22, 1]],
      },
    });
  },
);
```

`in` and `out` take the same [moves](from-scratch.md#moves) as in a scene file. `anim` takes keys of `[frame, value, curve]`, and a curve shapes the way to the next key. Frames count from the start of the beat: the bar enters at 14, after the push has landed.

## One film, two sizes

The film is written at 1920x1080. `--scale 2` makes it at 3840x2160, drawn anew at that size and not enlarged:

```sh
node film.ts --scale 2 --out film-4k.mp4
```

Places, sizes, fonts and the distances in `in` and `out` scale on their own. **Pixels you write inside `anim`, `shapes`, `mask` and `fx` do not:** pass them through `beat.px(680)`, as the bar above does.

## Pictures, clips, sound and fonts

```ts
beat.image({
  id: "photo",
  image: "img/photo.jpg",
  box: [960, 540],
  at: "center center",
});
beat.video({
  id: "clip",
  video: "img/clip.mp4",
  box: [1920, 1080],
  at: "center center",
});
scene.audio({ id: "music", audio: "sound/music.wav" });
scene.fontPaths("fonts");
```

These paths are read from the folder you run `node film.ts` in, and with `--write` from the folder the scene is written to. Your own program can name another folder with `cwd`: `renderScene(film, { out, cwd: "films" })`.

`@nakkash/sdk` 1.1.0 finds them only with `--write scene.json`; update to 1.1.1 or newer.

## Many films from data

Without the command line, `renderScene` makes a film from your own program. This makes one vertical film for each plan:

```ts
import { createScene, renderScene } from "@nakkash/sdk";

const plans = [
  { name: "Starter", price: "$9" },
  { name: "Team", price: "$29" },
  { name: "Studio", price: "$79" },
];

function film(plan: { name: string; price: string }) {
  const scene = createScene({
    width: 1080,
    height: 1920,
    fps: 30,
    dur: "3s",
    bg: "#0B0D12",
  });
  scene.text({
    id: "name",
    text: plan.name,
    fontSize: 88,
    weight: 500,
    at: ["center", 840],
    align: "center",
    in: "fade-up 24px 12f out-expo",
  });
  scene.text({
    id: "price",
    text: plan.price,
    fontSize: 260,
    weight: 700,
    at: ["center", 1040],
    align: "center",
    in: "fade-up 40px 14f out-expo @6f",
  });
  return scene;
}

for (const plan of plans) {
  const out = `${plan.name.toLowerCase()}.mp4`;
  const made = renderScene(film(plan), { out });
  if (!made.ok) throw new Error(made.stderr);
  console.log(`${out} in ${made.durationMs} ms`);
}
```

```text
starter.mp4 in 336 ms
team.mp4 in 333 ms
studio.mp4 in 335 ms
```

*Measured* on an M-series Mac, 90 frames at 1080x1920 each. `checkScene`, `verifyScene` and `renderContactSheet` are called the same way, and `writeSceneFile` saves the scene. For films a designer has made and others fill in, use [a template](fill-a-template.md) instead.

## With an agent

Install [the skill](for-agents.md), and ask for the film in TypeScript. The agent writes `film.ts`, runs `node film.ts --verify --json`, reads the problems and the sheet, and corrects the file until both are right.

## What a beat can hold

| Method | Draws |
|---|---|
| `text`, `rect`, `shapes` | type, rectangles, any outline |
| `image`, `video`, `audio`, `imageSequence` | files |
| `compLayer` | a composition made with `scene.comp`, used again |
| `camera`, `light`, `sphere` | a scene in 3D |
| `pivot`, `adjust` | a point other layers follow, effects over everything below |
| `layer` | any layer, as the [scene format](../design/scene-format.md) writes it |

`scene` has the same methods, for what runs through the whole film. Your editor completes the options of each; the package's [README](../../packages/sdk/README.md) lists what it exports.
