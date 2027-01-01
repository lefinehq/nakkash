### D533. A video that loses transparency says so

- **Decision:** when a rendered frame has clear px and the video's codec holds none, `nakkash render` says so on stderr after the line that names the file, with what would keep them: a folder of PNG files, or ProRes 4444 on macOS. The file is written and the exit code is 0.
  - It looks at the px and not only at `bg`: a scene with a clear background that something covers whole loses nothing, and nothing is said.
- **Why:** a lower third made to lie over other footage came out on black, and nothing said why until it was in the edit.
- **Not chosen:** refusing to write the file, since a clear background over black is often what a quick look needs; changing the codec to one that holds alpha, which the system may lack and which is not what was asked for.
