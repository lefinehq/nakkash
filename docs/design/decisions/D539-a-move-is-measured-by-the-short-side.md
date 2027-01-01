### D539. A move is measured by the short side of the canvas

- **Decision:** the limits of `judder`, `jump`, `easing`, `crowd` and `overlap` that are written in px are px of a canvas whose short side is 1080 px, as those of `contrast` and `small_text` are. They were px of a canvas 1080 px tall.
- **Why:** a portrait canvas of 1080 by 1920 px got a limit of 19.6 px a frame where a landscape one of 1920 by 1080 px gets 11 px, for the same layer making the same move. A phone shows both with the short side as wide as it is.
- **Not chosen:** the diagonal. It gives a square canvas a third limit, and the two rules on text would still measure otherwise.
