---
name: nakkash-data
description: Turns a small table (CSV or JSON) into a chart film in nakkash, with exact numbers - a count-up, growing bars, a line whose axis rescales, a ranking race, a whole split into shares, a before and after, or stairs whose width is time. Use when asked to animate statistics, a chart, a ranking over time, percentages or a headline number.
license: MIT
---

# Films from numbers

One table, one headline, one chart. The [`nakkash`](https://github.com/lefinehq/nakkash/blob/development/skills/nakkash/SKILL.md) skill covers the rest.

```sh
npm install @nakkash/sdk   # once in the project; Node 22.18 or newer, or Bun
node chart.ts race data/ice-cream.csv --verify   # check, and draw the frames to read
node chart.ts race data/ice-cream.csv --write race.json --out race.mp4
```

`chart.ts` and `data/` are in this skill's folder. If that is outside the project, run `npm install --prefix <its folder> @nakkash/sdk`.

## Choose the chart from the shape of the data

| What the numbers say | Chart | Table | Takes |
|---|---|---|---|
| there are this many | `count` | one row: what, how many | whole numbers |
| these differ | `bars` | label, value | 2 to 12 rows |
| it rose, then fell | `line` | time, value, evenly spaced | 3 to 40 rows |
| the order changed | `race` | time, then a column for each runner | 2 to 10 runners, 2 to 12 times |
| one whole, in parts | `share` | part, amount | 2 to 8 parts |
| it was, now it is | `pair` | before, after | 2 rows |
| each step came sooner, or later | `stairs` | what was reached, year or date | 3 to 10 rows |

## Give it the words

Above the CSV's header, as keys beside `rows` in JSON, or as options:

```
# title: Pistachio went from last to first
# unit: thousand scoops sold a summer
# source: Sample data, 2020 to 2025
```

- **`title`** says what the numbers show, in up to 40 characters.
- **`unit`** is written once, under the headline.
- **`source`** names who measured it and when.
- **Colour** comes from the subject: `ground`, `accent`, `mark`, and `colors` for a race or a share, all `#RRGGBB`.
- `highlight` picks a bar. `icon` and `each` set the picture a `count` draws and how many it stands for.

`data/` holds an invented sample for each chart, `charts/` the scenes made from them.

## Pace

| Beat | Time |
|---|---|
| before the data moves | 0.3-0.8 s, headline readable from frame 0 |
| one bar, or a headline number | 0.9-1 s, eased out; 0.1-0.15 s between bars |
| one row of a race | 1 s, with a short rest; 0.6 s beyond 7 rows |
| the finished chart | at least 2.4 s; in a film of 10 s and longer let something small keep moving, as `check` warns of a picture that stands still |

Ease the value, not only the opacity: a bar and its number run on one curve and agree on every frame.

## Honest charts

- Bars start at zero, so negative values are refused. In `race` and `line` the scale changes, but zero stays.
- Never invent a number: an empty cell is an error. Sample data says so in the frame.
- Between two rows of a `race` or a `line` the numbers are not measurements. They are exact on the frames printed.
- A `line` spaces its rows evenly.
- Heed the `note:` lines: a value rounded, a bar too small to see, shares that do not add to 100.

## Check the numbers in the picture

`--verify` draws the frames to read as `verify-sheet.png` and prints what each must say:

```
frame 416: 2025: Pistachio 158 | Mango 131 | Chocolate 119 | ...
```

Compare every number on the sheet with the table. Then look at frames close together over the main move (`--verify --sheet 130,136,142`) for words that collide.

## In a longer film

```ts
import { chart } from "./.claude/skills/nakkash-data/chart.ts";

const sales = chart("bars", "sales.csv", { title: "May was the best month" });
timeline.beat("sales", { dur: `${sales.frames}f`, bg: sales.ground }, sales.draw);
```

The scene must be 1920x1080 at 60 fps. The table may also be a list of objects.

## How the digits count

A counted number is one text of zeros, `0,000`. An animator on each digit moves it on with `char-offset`, whose value is the number divided by that digit's place: two keys count exactly, on any curve. A digit is centred in the room of its zero, so nothing shifts. To count in your own scene, copy the layer `number` of `charts/count.json`.

## Where this comes from

The method is adapted from motion-skills by iart.ai, under the MIT licence ([LICENSE.txt](LICENSE.txt)). The code is our own.
