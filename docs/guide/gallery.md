Status: Draft · 2026-11-29

# Gallery

Every film on this page is rendered by nakkash from a scene file in the repository, written from scratch with the built-in `Inter Variable` and no media files. Each passes `nakkash check` with nothing found, and a test keeps it so. Open a scene beside its description to see how a move is written.

## Showcase films

Flagship motion films rendered natively by nakkash.

| | | |
|:---:|:---:|:---:|
| [![Velo](../media/showcase/velo.gif)](../../examples/showcase/README.md#velo) | [![Koma](../media/showcase/koma.gif)](../../examples/showcase/README.md#koma) | [![Forma](../media/showcase/forma.gif)](../../examples/showcase/README.md#forma) |
| [Velo](../../examples/showcase/README.md#velo) | [Koma](../../examples/showcase/README.md#koma) | [Forma](../../examples/showcase/README.md#forma) |

| | |
|:---:|:---:|
| [![Solis](../media/showcase/solis.gif)](../../examples/showcase/README.md#solis) | [![Lumen](../media/showcase/lumen.gif)](../../examples/showcase/README.md#lumen) |
| [Solis](../../examples/showcase/README.md#solis) | [Lumen](../../examples/showcase/README.md#lumen) |

## Advanced examples

One idea each, using what the format can do: text animators, shape operations, a 2.5D camera, nested compositions with effects, and one master that `nakkash batch` turns into several formats.

| | | |
|:---:|:---:|:---:|
| [![Kinetic typography](../media/examples/kinetic-type.gif)](../../examples/advanced/README.md#kinetic-typography) | [![Shape design](../media/examples/shape-mark.gif)](../../examples/advanced/README.md#shape-design) | [![Camera and depth](../media/examples/camera-depth.gif)](../../examples/advanced/README.md#camera-and-depth) |
| [Kinetic typography](../../examples/advanced/README.md#kinetic-typography) | [Shape design](../../examples/advanced/README.md#shape-design) | [Camera and depth](../../examples/advanced/README.md#camera-and-depth) |
| [![Product and UI reveal](../media/examples/ui-reveal.gif)](../../examples/advanced/README.md#product-and-ui-reveal) | [![Four variants of one master](../media/examples/variants.gif)](../../examples/advanced/README.md#programmable-variants) | |
| [Product and UI reveal](../../examples/advanced/README.md#product-and-ui-reveal) | [Programmable variants](../../examples/advanced/README.md#programmable-variants) | [App on a tracked phone](../../examples/advanced/README.md#app-on-a-tracked-phone) |

## First examples

Short scenes that show the format's basics: a title and a card, a social film in beats, a lower third, a 3D title card, a template with an instance, styles written once, and a scene split into files. They are listed with what each shows in [Examples](../../examples/README.md).

## Render one yourself

```sh
nakkash render examples/advanced/kinetic-type.json --out kinetic-type.mp4
```

The GIFs here are cut down for the page; the render is the full film at the scene's size and frame rate.
