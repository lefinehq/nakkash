### D543. Windows has a release and tests of its own

- **Decision:** each release has an archive for `x86_64-pc-windows-msvc`, and the tests run on Windows in the merge queue and on pushes, beside Linux.
- **The binary holds the C runtime.** A clean Windows has none, and the program stopped there with a missing `VCRUNTIME140.dll`. `.cargo/config.toml` says so for every build from the repository, so what is tested is what is released.
- **The archive is a `.zip`,** which Windows opens without a tool. The others stay `.tar.gz`, which keeps the binary executable.
- **H.264** comes from the maker's own build of the library that Linux uses ([D184](D184-h-264-on-linux-from-a-fetched-library.md)), pinned by hash and fetched by `nakkash codecs fetch`. Sound goes into `.mov` and `.wav`; an MP4 with sound needs the system's AAC encoder, which is not bound on Windows yet.
- **Left out of the tests there:** `nakkash-eval`, our own measuring tool, which is built on process groups.
- **Files are checked out as they are committed** (`.gitattributes`), so fixtures and snapshots read the same bytes on every system.
- **Not chosen:** asking people to install the C++ runtime, and building the library ourselves, which would take its patent licence away.
