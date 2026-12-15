HyperFrames renders HTML compositions to video. This folder is a HyperFrames project with its packages installed in `node_modules`; `npx hyperframes docs` lists its documentation. GSAP is at `assets/gsap.min.js`: load it from there, as renders do not reach the network.

Write the composition as `index.html` in this folder, at the brief's size and length. It is rendered with:

    npx hyperframes render . -o video.mp4
