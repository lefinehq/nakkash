# Flagship showcases

Five motion films rendered natively by `nakkash`, combining multi-composition choreography, typography, effects, masks, and pre-rendered media plates. The brands in them are invented for the films.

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

| Showcase | Kind | Scene | Format | Compositions |
|---|---|---|---|---|
| **Velo** | Launch film | [`velo.json`](velo.json) | 1920×1080, 24 fps, 12.6 s (`302f`) | 19 comps |
| **Solis** | Brand and site | [`solis.json`](solis.json) | 1920×1080, 24 fps, 18.6 s (`446f`) | 24 comps |
| **Lumen** | Product tool | [`lumen.json`](lumen.json) | 1920×1080, 24 fps, 17.5 s (`420f`) | 46 comps |
| **Koma** | Hardware film | [`koma.json`](koma.json) | 1920×1080, 24 fps, 18.8 s (`450f`) | 32 comps |
| **Forma** | Design suite | [`forma.json`](forma.json) | 1920×1080, 24 fps, 19.5 s (`468f`) | 25 comps |

## Velo

![Velo](../../docs/media/showcase/velo.gif)

[`velo.json`](velo.json) — Launch film. 1920×1080, 24 fps, 12.6 s (`302f`), 19 compositions. A studio site comes together in an editor, then a title cuts through glass and light.

```sh
nakkash render examples/showcase/velo.json --out velo.mp4
```

## Solis

![Solis](../../docs/media/showcase/solis.gif)

[`solis.json`](solis.json) — Brand and site. 1920×1080, 24 fps, 18.6 s (`446f`), 24 compositions. A mark, a storefront and the code behind it, in one cut.

```sh
nakkash render examples/showcase/solis.json --out solis.mp4
```

## Lumen

![Lumen](../../docs/media/showcase/lumen.gif)

[`lumen.json`](lumen.json) — Product tool. 1920×1080, 24 fps, 17.5 s (`420f`), 46 compositions. Objects orbit a line of type, then a node canvas builds the shot.

```sh
nakkash render examples/showcase/lumen.json --out lumen.mp4
```

## Koma

![Koma](../../docs/media/showcase/koma.gif)

[`koma.json`](koma.json) — Hardware film. 1920×1080, 24 fps, 18.8 s (`450f`), 32 compositions. A field recorder in bronze, told one line of type at a time.

```sh
nakkash render examples/showcase/koma.json --out koma.mp4
```

## Forma

![Forma](../../docs/media/showcase/forma.gif)

[`forma.json`](forma.json) — Design suite. 1920×1080, 24 fps, 19.5 s (`468f`), 25 compositions. One site across three screens, an archive and a poster.

```sh
nakkash render examples/showcase/forma.json --out forma.mp4
```
