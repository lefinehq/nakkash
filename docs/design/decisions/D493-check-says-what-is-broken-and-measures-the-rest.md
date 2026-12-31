### D493. `check` says what is broken and measures the rest

- **Decision:** `nakkash check` reports a finding as an error or a warning only where the scene is broken whatever its maker meant. Everything else it measures is a number without a verdict, counted on one line and listed when asked for.
  - **Broken:** `flash` (`E`, not safe to watch), `pin` (`E`, the layer draws nothing) and `no_frame` (`W`, the clip has run out). Only an `E` makes the command exit 1.
  - **Measured:** `offscreen`, `unsafe`, `judder`, `text_hold`, `easing`, `crowd`, `overlap`, `contrast`, `upscale`, `still` and `small_text`. A scene checked for itself prints `MEASURED 4: offscreen 2, contrast 2; list them with --measure`.
  - **`--measure`** lists them, all or those of the rules named (`--measure=contrast,judder`), as `M` lines: `M judder badge 1-10f 150px/f >11; edit: badge mblur=true`. The number after `>` or `<` is the reference it is past.
  - **`nakkash edit` and `check --baseline`** list what was added, measurements too: that a title now leaves the frame is news about the edit just made. They exit 1 only for something broken.
  - **`--json`** keeps `violations` for what is broken, and gives `measured`, the counts, and `measurements`, the list `--measure` asks for.
  - **`--fix`** applies the edits of what is listed, so a measurement is changed only when it was asked about.
  - **A copy keeps being held to its original.** `batch`, `vary` and the check of a template's instance compare a scene with the master or template it was made from, nobody looks at each one, and what is worse than there still fails ([D78](D078-generated-variants-move-along-measured-axes-and-pass-when.md), [D91](D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)).
  - A layer's `"check":{"judder":"intended"}` is still read and leaves the measurement out. A scene no longer needs it.
- **Why:**
  - The limits describe one kind of film. On 41 templates made by professional designers, the marks left aside, the check printed 1,132 lines: 3 templates had none, and 30 had an error. Letters that bleed off the frame, a cut every six frames and faint type behind a title are what those films are made of.
  - An agent mends what a check calls an error. It then either flattens the film or marks every layer as intended, and a report that is always marked away reads as noise when something is wrong.
  - With only what is broken, the same 41 templates give 2 lines, both a clip that ran out. Each planted fault is still found by its own rule.
- **Not chosen:**
  - Limits taken from what professional films usually do. That is a mould as well, only a wider one.
  - A kind of film named in the scene (`"kind":"showreel"`) with limits of its own. The next film is of no kind on the list.
  - Dropping the measurements. How long a line can be read and how strongly it stands out are worth knowing; whether they suit the film is read from its frames.
