### D486. An `expand` may move the area an outline covers, without loops

- **Decision:** the shape modifier `expand` takes `loops`. With `keep`, the default, each side is moved and joined as before, and where an outline is narrower than twice the amount its sides cross and leave loops that run backwards. With `cut` the area is moved: outwards by an amount above 0 whichever way its outline runs, and nothing is left of what is narrower than twice an amount below 0. The importer of compositions of nodes writes `cut` for every closed shape; the one of projects writes nothing, as its original keeps the loops.
- **How:** the outline is first made into simple contours that run one way round the area; each side is moved, and corners that turn in are joined through the corner itself; what the result winds round that way is the area.
- **Why:** a star shrunk past the width of its points showed a blob at each point: the loops there were filled as if they were part of it.
- **Rejected:** cutting the loops for every `expand`: the original of projects shows them, and our frames match it.
