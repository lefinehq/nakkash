### D383. What a `.motn` publishes becomes slots

- **Decision:** a file lists the parameters and controls it publishes, each with the designer's name for it. One that a property of the scene follows becomes a slot under that name ([D53](D053-a-mogrt-imports-as-its-project-with-its-controls-as-slots.md)); the others are listed in the report as controls the project does not keep (`crates/nakkash-import/src/motn/layers/slots.rs`).
  - **A parameter** that one property has as it is: words, colours of a fill or a line, how wide a line is, a place, a scale, how much shows. Every property that only repeats it through links ([D382](D382-links-controls-and-behaviours-of-a-motn-become-keys.md)) is set by the same slot.
  - **A slider** that sets one parameter, evenly between two values, is a slot of that parameter with those bounds, in its unit and not from 0 to 1.
  - **A checkbox, a menu, or a slider that sets several** has no slot. The scene is as the control stands in the file.
  - **A place** is a slot only for the object it is on: another group counts from another point.
- **What a slot does not reach is named.** Where a sum, a factor, a bound or the measure of a text stands between a slot and what follows it, the follower was worked out once and stays; the report names it with the slot.
- **Shared:** marking a property for the control that sets it, and reading the marks back once every layer has its place, came with the import of compositions of nodes ([D361](D361-a-composition-of-nodes-imports-as-stacks-of-layers.md)). It is now `marks.rs`, used by both.
- **Rejected:** a slot for each menu that switches between copies of the scene. One file at hand publishes 98 controls; the copies would be their product.
