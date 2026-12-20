# Flagship showcases

Five motion films rendered natively by `nakkash`, combining multi-composition choreography, typography, effects, masks, and pre-rendered media plates.

## Rendering locally

Each scene JSON is checked into this folder with relative `assets/...` paths. The external media plates and fonts are shipped as a separate release asset pack (`nakkash-showcase-assets-v1.0.0.tar.gz`) so cloning the repository stays lightweight.

Fetch and verify the asset pack once:

```sh
./examples/showcase/fetch-assets.sh
```

Then render any showcase natively with `nakkash`:

```sh
nakkash render examples/showcase/velo.json --out velo.mp4
```

## Films

| Showcase | Scene | Format | Composition |
|---|---|---|---|
| **Velo** | [`velo.json`](velo.json) | 1920×1080, 24 fps, 12.6 s (`302f`) | 19 comps |
| **Koma** | [`koma.json`](koma.json) | 1920×1080, 24 fps, 18.8 s (`450f`) | 32 comps |
| **Forma** | [`forma.json`](forma.json) | 1920×1080, 24 fps, 19.5 s (`468f`) | 25 comps |
| **Solis** | [`solis.json`](solis.json) | 1920×1080, 24 fps, 18.6 s (`446f`) | 24 comps |
| **Lumen** | [`lumen.json`](lumen.json) | 1920×1080, 24 fps, 17.5 s (`420f`) | 46 comps |

### Velo

![Velo](../../docs/media/showcase/velo.gif)

```sh
nakkash render examples/showcase/velo.json --out velo.mp4
```

### Koma

![Koma](../../docs/media/showcase/koma.gif)

```sh
nakkash render examples/showcase/koma.json --out koma.mp4
```

### Forma

![Forma](../../docs/media/showcase/forma.gif)

```sh
nakkash render examples/showcase/forma.json --out forma.mp4
```

### Solis

![Solis](../../docs/media/showcase/solis.gif)

```sh
nakkash render examples/showcase/solis.json --out solis.mp4
```

### Lumen

![Lumen](../../docs/media/showcase/lumen.gif)

```sh
nakkash render examples/showcase/lumen.json --out lumen.mp4
```
