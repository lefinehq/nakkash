nakkash renders a JSON scene file without a browser. The `nakkash` command is on PATH: `nakkash --help` lists its commands, `nakkash skill` its agent guidance, and `nakkash check scene.json` reports problems without rendering.

Write the scene as `scene.json` in this folder. It is rendered with:

    nakkash render scene.json --out video.mp4
