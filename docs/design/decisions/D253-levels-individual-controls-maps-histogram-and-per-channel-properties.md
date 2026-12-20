### D253. Map individual-control levels to per-channel and RGB `levels` items

**Context:** Projects that animate or expression-drive individual levels sliders use the
individual-controls levels effect (`ADBE Pro Levels2`), which stores the same 108-byte histogram
payload as the combined levels effect alongside separate animatable properties for RGB, red, green,
blue, and alpha (`input-black`, `input-white`, `gamma`, `output-black`, `output-white`). Previously
this effect was left unmapped, dropping 32 effect instances in the corpus.

**Decision:** Map `ADBE Pro Levels2` onto the existing `levels` item kind:
- Decode the 108-byte histogram parameter through the existing `To::Levels` path for static defaults.
- Map the five RGB individual controls directly onto the main `levels` item so static overrides,
  keyframes, and evaluated expressions take precedence.
- Introduce `To::ChannelLevel(channel, property)` and upgrade `Out::before` to store full `Out`
  steps (including `anim`), so per-channel red, green, blue, and alpha controls emit or merge into
  their respective preceding `levels` steps before the RGB step, matching the channel-then-RGB
  application order.

**Consequences:** No scene format change is required; `nakkash-import` maps both static histograms
and animated or expression-driven per-channel levels onto the existing `levels` effect.
