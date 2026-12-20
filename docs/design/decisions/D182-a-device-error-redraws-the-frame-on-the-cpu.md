### D182. A device error redraws the frame on the CPU

**Status:** accepted, 2026-12-16.

**Context.** On the GPU path ([D74](D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md)) an error the device reports, such as an allocation it cannot satisfy, goes to the GPU library's error handler, which by default panics: a corpus run on a card smaller than a sample needs ended there. [D181](D181-gpu-memory-is-held-within-a-device-budget.md) holds the pool within a device budget, but the budget is a plan, not a promise: the driver, other processes, or a frame costlier than any before it can still exhaust the card. A run that is to measure the GPU path over the whole corpus must go on, and must never keep a frame whose work was lost.

**Decision.**

- The GPU installs a handler for every error no scope catches, and a callback for a lost device (not one destroyed on purpose). Each counts the error and keeps the first one's words; none panics.
- A new buffer is made inside an out-of-memory scope. When the device has not the memory for it, the error is counted and the pool's budget comes down to what it held without that buffer, so frames admitted after it ([D181](D181-gpu-memory-is-held-within-a-device-budget.md)'s planning) fit what the device actually gave.
- A buffer in use when an error was reported is dropped when given back, not kept for reuse: it may be the one the device could not make. The next buffer taken after an error first lets every idle buffer go, so the memory the device ran out of is given back.
- The accelerator interface gains `faults` (errors reported so far) and `redrawn` (count a frame drawn again), no-ops by default. `render_on` reads `faults` before and after drawing a frame with an accelerator; when it moved, the frame is drawn again on the CPU, the reference, and counted. The error is not told apart by the frame it came from: frames drawn beside a failing one are drawn again too, as work recorded together is lost together.
- `Tally` reports `faults`, `first_fault` and `redrawn`; `render --gpu` prints them when there was an error.

**Why.** wgpu reports errors per device, not per frame, and work from every drawing thread is recorded into one encoder: a lost submission can hold any frame's work. Redrawing every frame that overlapped an error is the only rule that never keeps a lost frame, and it is cheap, since errors are rare. Drawing a failed frame on the CPU gives the reference, never a different approximation, so a GPU run's numbers stay honest; the counts let a caller (the coming `fidelity --gpu`) record how many frames were not drawn on the GPU. Shrinking the budget on an out-of-memory error turns one failure into tighter admission instead of a failure on every following frame.

**What is verified and what is derived.** Verified by tests: an accelerator whose copies back report an error and come back empty draws every frame of the hand-over scenes as the CPU does, each counted once; one without errors redraws none; on the GPU a buffer past the device's largest is a counted error, not a panic, and is dropped when given back; the pool drops a buffer in use at an error and lets idle ones go once after it. A real out-of-memory on a card is not reproducible in tests; that path shares the handler and the redraw with the tested ones. A device lost during a wait still ends the run inside the library (its poll treats that as fatal); this decision does not cover it.

**Consequences.** A GPU run goes on past an allocation the device refuses, with the frame drawn on the CPU and the event counted and reported. The next step, `fidelity --gpu`, records per sample how many frames were drawn on the GPU and how many were drawn again.
