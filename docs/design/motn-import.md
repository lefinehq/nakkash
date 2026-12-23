Status: Draft · 2026-12-23

# `.motn` import

`nakkash inspect title.moti` prints what a `.motn` project, or a `.moti`, `.moef` or `.motr` template, holds: its objects as they are nested, each with the parameters that differ from their defaults, the behaviours, filters and masks on it, and what the file publishes ([D380](decisions/D380-a-motn-is-read-as-objects-inside-one-another.md)). Turning one into a scene is not built yet.

```text
$ nakkash inspect title.moti
project 5.7 200x100, 25 fps, 50 frames
publishes "Words": 2/369 of #30
Group "Boxes" #21, 0s-1.96s
  Shape "Box" #10, 0s-1.96s
    Transform/Position/X 2 keys 0s-1.96s, -50 to 50, codes [15]
    Shape/Size/Width 40
    Fade In/Fade Out "Fade" #11, 0s-1.96s
      Fade In Time 5
```

## How a file is laid out

- **Kinds.** The top of the file lists the kinds of object it uses, each with a code and a number. The code is the same in every file and language; the number is this file's own, and objects refer to it.
- **Objects** are inside one another, the first on top. A group holds objects; behaviours, filters and masks are on the object they change. The files a project uses are clips in a list at its end, and pictures refer to them by number.
- **Times** are ratios, `302080 153600 1 0`: a value and how many of them make a second. An object has the first and the last frame it shows in, on the clock of the whole project however deep it is, and where the 0 of its own clock is. Its keys are on that clock.
- **Parameters** have a number, a name in the application's language, a value and what it is by default. Those that lead to one another are its path: `1/100/101/1` is the position's first side in every file.
- **Keys** have a time, a value, handles as offsets from the key, and most a code for how they move on.
- **Space** is px with y up. The origin of a group is the middle of what it is in, that of the project the middle of the frame. Angles are radians against the clock, scales and opacities factors.
- **Rigs** hold controls: a checkbox, a menu or a slider. A rig behaviour on an object keeps the value of one parameter for each state of a control.
- **Links** set a parameter by another one, or by the size of an object.

## What nobody has explained

Keys with the codes 0, 6 and 13 to 17. The reader keeps them and the report counts them by number.

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| Hardened XML | `xml.rs` |
| Times, numbers and paths | `motn/value.rs` |
| The kinds of object by their codes | `motn/kinds.rs` |
| Which element holds what | `motn/decode.rs` |
| The model, and the tree `inspect` prints | `motn/model.rs`, `motn/tree.rs` |
