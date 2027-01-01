### D529. Kept blocks give way to a block a frame needs

- **Decision:** before the allocator maps a fresh big block, it lets go of the blocks kept for reuse that would put the process over its budget. The budget tells it how much may be mapped at once: the budget in force, less the most seen resident beside the big blocks.
- **Why:** the budget only trimmed kept blocks when a grid was made or let go, and learnt what else a render holds from readings. Two frames that end together each ask for an 8-bit image, which is no grid, so nothing was trimmed for them. In 160 renders under a budget, 3 went over it, by up to 5.4 MiB, each with 132 to 244 MiB of kept blocks that nobody needed ([D90](D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md)).
- **How:** the allocator counts the big blocks in use and the kept ones exactly, and counts a block before it maps it, so threads that map at once see each other's blocks.
- **What does not change:** a block in use is never refused, so a frame that needs more than the budget is still drawn, and no pixel changes: what is kept only saves time.
- **Rejected:** a larger reserve for what may rise between two readings, which is a guess and takes room from every render; and a higher limit in the test that caught this.
- **Verified** by 160 renders under a budget with the ceiling, idle and beside a load, in turns with the 160 without: none over, the same pixels; and by unit tests of the store.
