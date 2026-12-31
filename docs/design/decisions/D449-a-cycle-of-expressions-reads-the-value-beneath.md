### D449. A cycle of expressions reads the value beneath

- **Decision:** where expressions read one another in a circle, a property read while it is itself evaluated gives its value beneath the expression. What is computed from such a value holds only until the outermost evaluation ends, so each property is still baked from its own evaluation. This replaces "a cycle is reported" of [D38](D038-expressions-are-baked-at-import.md).
- **Why:** character rigs depend on it. A widely used one turns a joint by a value that is computed from the joint's own place, and reading a place reads the rotation again. Reported as a cycle, none of the rig's expressions was baked and the limb was missing. The player of Lottie files answers such a read with the value beneath.
- **Which one is cut** depends on where the evaluation starts, so two properties that truly define each other may each give another value. The order is that of the project.
- **Not chosen:**
  - Running the circle until its values settle. The original does not, and a circle need not settle.
  - Dropping a lent value as soon as the property it rests on is done. A few dozen expressions that all read one another would then take longer than any limit.
