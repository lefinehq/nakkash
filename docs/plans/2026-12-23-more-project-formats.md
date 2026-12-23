Status: Built, steps 1 to 3 · 2026-12-23

# Importing more project formats

**Goal:** `nakkash import <file>` and `nakkash inspect <file>` take project files other than `.aep`, starting with `.prproj`, through one mapping ([D350](../design/decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md)). The existing `.aep` and `.mogrt` imports stay byte for byte the same.

## The shape

```mermaid
flowchart LR
    file[file] --> open["format::open: which format, by its first bytes"]
    open --> own["the format's own model (Opened)"]
    own --> inspect[nakkash inspect]
    own --> layered["the layered project (Layered)"]
    layered --> map["map.rs: one mapping"]
    map --> scene[scene and report]
```

| A format writes | A format gets |
|---|---|
| `Format`: its extension, how to recognise a file, how to read one | the choice between formats, and the error that lists them |
| `Opened`: its model printed as a tree and as JSON, its counts | `nakkash inspect`, its `--json`, and the counts in the report |
| `Opened::layered`: compositions, layers, properties by match name, and notes on what is left out | effects, blend modes, masks, text, footage, slots, font substitution, layout measuring, the report |

## Steps

1. **Shared ground.** The two traits, the choice by content, and the `.aep` and `.mogrt` readers behind them. Gate: every committed fixture and the corpus import byte for byte as before.
2. **`.prproj`.** Bounded unpacking and XML, the graph of objects, then sequences, tracks, clips, nested sequences, speed, motion and opacity with their keys, effects by match name, transitions, track mattes, sound levels, texts, shapes and masks. Gate: own fixtures for each feature, malformed files refused with a reason, and a comparison with original renders where an openly licensed project comes with one.
3. **Templates made in an editing app.** A `.mogrt` whose project is a `.prgraphic`, with the controls whose value tells what they drive as slots ([D352](../design/decisions/D352-a-control-the-project-does-not-keep-is-bound-by-its-value.md)).

## Rules for a reader

- A file is untrusted: what it unpacks to, how deep it nests and how often its parts are read are bounded, and a damaged file is an error with a reason, never a panic.
- What a reader meets and does not know is named in the report with its place. Nothing is left out in silence.
- Fixtures are written for the test. No file of someone else's, or anything taken from one, is committed.
