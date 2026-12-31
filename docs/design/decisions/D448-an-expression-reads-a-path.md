### D448. An expression reads a path

- **Decision:** an expression evaluated at import ([D38](D038-expressions-are-baked-at-import.md)) reads a path as a value, with the calls the language gives it: `points`, `inTangents`, `outTangents`, `isClosed`, `pointOnPath`, `tangentOnPath` and `normalOnPath`, on a property at a time as well. Between keys the path is the one the scene draws there. What it gives may be that path, or one made of its parts.
- **Why:** a path read before stopped the expression, and the layer kept the path stored under it, which is not the one drawn. Every expression on a path in the Lottie test files but one only copies the path of another layer or group. Animation projects do the same, and also place a layer at a point of a path.
- **Not chosen:** following a plain reference without evaluating it. It would serve the copy and nothing else, beside an evaluator that already takes and gives paths.
- **Lengths** are measured over 64 straight pieces a side, which puts a point within 0.05 px of its place on a quarter circle of 500 px radius.
