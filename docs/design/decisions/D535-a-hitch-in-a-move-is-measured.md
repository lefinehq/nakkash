### D535. A hitch in a move is measured

- **Decision:** `check` measures `jump`: in the middle of a move, one step that is more than 6 times as long as both the step before it and the step after it, and farther than the limit of `judder` (11 px a frame on a canvas whose short side is 1080 px): `M jump card 45-45f 12x >6`. Both neighbours must move at least 0.1 px. It counts as a measurement and never as a fault ([D493](D493-check-says-what-is-broken-and-measures-the-rest.md)); a layer leaves it out with `"check":{"jump":"intended"}`.
- **Why:**
  - Two stretches of keys that do not meet leave one long step between them. `judder` passes it on purpose, since it looks for runs of an eighth of a second, and nothing else told of it.
  - Cutting a layer from one place to another in mid-move is also a style, so the number is told and not judged.
- **Not chosen:**
  - Steps from or to rest. An arrival with a sharp curve, a layer that starts to move after a hold and a `hold` key between two places all look like that.
