### D542. Windows reads its own machine

- **Decision:** on Windows nakkash reads the machine's memory and what is free of it, its job's limit, what the process holds and has used, and a volume's free space, as it does on macOS and Linux. Big blocks are mappings of their own there too, kept and given back by the same store ([D97](D097-big-blocks-are-kept-in-one-store-inside-the-budget-and-the.md)).
- **Why:** none of it was known there. Every render was planned with 1 GiB, whatever the machine had, and nothing held it to its budget.
- **Pressure** is read from the physical memory left, with the thresholds Linux has.
- **Not known there:** swap, since the system counts memory it has promised together with what it has written out, page faults that read from storage, which it counts with all others, and what is written to storage, which it counts with what goes to a pipe or a console. All three are left out, never guessed.
- **The system is named** by its build and its update, `Windows build 20348, update 2849`, so records of drawn frames are taken on the machine that made them ([`system`](../../../crates/nakkash-machine/src/lib.rs)). The maths functions are part of the program there ([D543](D543-windows-is-a-platform-of-its-own-release-and-tests.md)), so the build of nakkash stands for them.
- **Paths are written for the scene.** Windows resolves a path to one marked `\\?\`, which takes no `/` and which no scene can hold; the mark is left off where the path names the same file without it. No path leads from one drive to another, so a file on another drive than the scene is named whole, `D:/clips/a.mov`.
- **The command runs on 8 MiB of stack,** as it does on macOS and Linux. Windows gives a program 1 MiB, and a render ran past it.
- **Where:** `windows.rs` in `nakkash-machine`, the crate that may hold unsafe code ([D48](D048-unsafe-code-lives-only-in-platform-bindings.md)), through `windows-sys` (MIT or Apache-2.0), which was in the tree already.
