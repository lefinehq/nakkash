Remotion renders React components to video. This folder is a Remotion project with its packages installed in `node_modules`; the assets are also in `public/`, for `staticFile()`.

Write `src/index.ts`, which registers a root holding one composition with the id `main`, at the brief's size, frame rate and length, and any other files under `src/` it needs. It is rendered with:

    npx remotion render src/index.ts main video.mp4
