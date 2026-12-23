### D217. A bench measures an agent's work with a command of the caller's

- **Decision:** `nakkash bench --measure <command>` measures what the agent left with a shell command the caller gives, in place of the bench's own `check` and render of `scene.json`. The command runs in the brief's folder after the agent, with the brief on stdin and its path in `NAKKASH_BRIEF`, its output in `measure.log` and `measure.err`, and is stopped after `--timeout` like the agent. The fields of the JSON object on its last line join the brief's record; a field the bench writes itself (the brief, the agent's run and cost) keeps the bench's value, and a last line that is not an object adds `measure_error`. The record also holds `measure_seconds` and `measure_exit`. Without `--measure` nothing changes.
- **Why:**
  - A fair comparison keeps the agent, the model and the prompt the same and changes only the tool ([bench/README.md](../../../bench/README.md)). The bench could only measure a nakkash scene, so the cost of writing the same brief with another tool had to be gathered by a second harness with its own agent runner and cost parser.
  - With the measuring step a command, one bench runs the agent and reads its cost for every tool, and the tool-specific part, how to render and check what was written, stays a script outside the engine ([bench/compare/](../../../bench/compare/README.md)).
- **Consequences:** The records of a measured run have no `scene`, `errors` or `findings` unless the command reports them; the terminal line shows the render time and `valid` when the command reports them. The command is run as given, so it is as trusted as `--agent`.

Status: Accepted · 2026-12-17
