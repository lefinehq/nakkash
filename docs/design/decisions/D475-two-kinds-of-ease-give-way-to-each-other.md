### D475. Two kinds of ease give way to each other

- **Decision:** a curve that enters by one ease and leaves by another of the same kind has half of its way for each, as before. Where the two are of different kinds, both run over the whole way, and the value goes from the first to the second by a weight of its own, `Quint` eased at both ends: `in(t) + (out(t) - in(t)) * w(t)`, with `w(t) = 16 t^5` up to the middle and `1 - 16 (1 - t)^5` after it.
- **Why:** the halves of two kinds were put after each other, which is 0.08 from the original at two thirds of a way that enters by `Sine` and leaves by `Cubic`.
- **Evidence:** a bar at the value of such a curve, at six parts of the way, for `Sine` to `Cubic`, `Cubic` to `Sine`, `Quad` to `Expo` and `Back` to `Quad`. The weight that explains each place is the same for all four, and is this one within 0.001. `Sine` at both ends is the usual curve.
