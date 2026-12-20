Status: Accepted · 2026-12-20

# Gallery

Five flagship motion films rendered natively by nakkash from scene files in this repository. Each scene combines multi-composition choreography, typography, effects, masks, and pre-rendered media plates from the showcase asset pack.

## Showcase films

See [Flagship showcases](../../examples/showcase/README.md) for full details and scene links.

| Preview | Film | Scene |
|---|---|---|
| [![Velo](../media/showcase/velo.gif)](../../examples/showcase/README.md#velo) | [**Velo**](../../examples/showcase/README.md#velo) — *Launch film*<br>A studio site comes together in an editor, then a title cuts through glass and light. | [`velo.json`](../../examples/showcase/velo.json)<br>1920×1080, 24 fps, 12.6 s, 19 comps |
| [![Solis](../media/showcase/solis.gif)](../../examples/showcase/README.md#solis) | [**Solis**](../../examples/showcase/README.md#solis) — *Brand and site*<br>A mark, a storefront and the code behind it, in one cut. | [`solis.json`](../../examples/showcase/solis.json)<br>1920×1080, 24 fps, 18.6 s, 24 comps |
| [![Lumen](../media/showcase/lumen.gif)](../../examples/showcase/README.md#lumen) | [**Lumen**](../../examples/showcase/README.md#lumen) — *Product tool*<br>Objects orbit a line of type, then a node canvas builds the shot. | [`lumen.json`](../../examples/showcase/lumen.json)<br>1920×1080, 24 fps, 17.5 s, 46 comps |
| [![Koma](../media/showcase/koma.gif)](../../examples/showcase/README.md#koma) | [**Koma**](../../examples/showcase/README.md#koma) — *Hardware film*<br>A field recorder in bronze, told one line of type at a time. | [`koma.json`](../../examples/showcase/koma.json)<br>1920×1080, 24 fps, 18.8 s, 32 comps |
| [![Forma](../media/showcase/forma.gif)](../../examples/showcase/README.md#forma) | [**Forma**](../../examples/showcase/README.md#forma) — *Design suite*<br>One site across three screens, an archive and a poster. | [`forma.json`](../../examples/showcase/forma.json)<br>1920×1080, 24 fps, 19.5 s, 25 comps |

## Short reels

Four 9:16 vertical cuts rendered with nakkash, with voice-over and music.

| | | | |
|:---:|:---:|:---:|:---:|
| ![Scenes are JSON](../media/showcase/wj-json.gif) | ![Native engine](../media/showcase/wj-native.gif) | ![Auto check](../media/showcase/wj-check.gif) | ![Made for agents](../media/showcase/wj-agents.gif) |
| **Scenes are JSON** | **Native engine** | **Auto check** | **Made for agents** |

## Render one yourself

Fetch and verify the showcase asset pack once, then render any film natively with `nakkash`:

```sh
./examples/showcase/fetch-assets.sh
nakkash render examples/showcase/velo.json --out velo.mp4
```

For minimal self-contained scenes that need no external assets, see [Examples](../../examples/README.md). The previews on this page are cut down for the web; each render writes the full film at the scene's native resolution and frame rate.
