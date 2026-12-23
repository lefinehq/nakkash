Status: Draft · 2026-12-23

# `.comp` and `.setting` import

`nakkash inspect title.comp` prints a composition of nodes as its file has it: every tool with the inputs it states, what each is wired to, the keys of its splines, and the inputs a macro publishes ([D360](decisions/D360-node-compositions-are-read-as-data.md)). A `.setting` holds some tools without a composition around them, such as a title made to be reused, and reads the same way.

```text
$ nakkash inspect title.comp
composition, 25 fps, frames 10-69, saved by "Test 1.0"
  Saver "Out"
    Input <- Over.Output
  Loader "Photo"
    file "/shoot/photo.png", 1 frames
  Merge "Over"
    Blend <- Fade.Value
    Background <- Photo.Output
    Foreground <- Title.MainOutput1
    ApplyMode = choice "Screen"
  BezierSpline "Fade"
    2 keys, frames 10-25, 0 to 1
```

`nakkash import` does not turn them into scenes yet.

## How a file is laid out

- The file is text: one table, whose entries are values or further tables. It is read as data and never run. It often ends with a zero byte.
- A tool is `Name = Kind { Inputs = { … } }`. An input holds a value, or the tool and output it is wired to (`SourceOp`, `Source`), or an expression, which stays text.
- Only what differs from the application's defaults is stated.
- Times are frames, which may be fractions or negative. Positions are fractions of the picture with y up.
- A spline's handles are absolute points, a frame and a value, so a segment is a cubic from a key through its right handle and the next key's left one.
- A group or a macro holds its own `Tools`, the inputs it publishes (`InstanceInput`) and its outputs (`InstanceOutput`).

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| Text into tables, bounded | `nodes/table.rs` |
| Which entry holds what | `nodes/decode.rs` |
| The model, and the tree `inspect` prints | `nodes/model.rs`, `nodes/tree.rs` |
