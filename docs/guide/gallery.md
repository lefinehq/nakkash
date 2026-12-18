Status: Draft · 2026-11-29

# Gallery

Every film on this page is rendered by nakkash from a scene file in the repository, written from scratch with the built-in `Inter Variable` and no media files. Each passes `nakkash check` with nothing found, and a test keeps it so. Open a scene beside its description to see how a move is written.

## Showcase films

Long films in several acts, each act a composition, with something meaningful moving at every moment.

| | | |
|:---:|:---:|:---:|
| [![Product launch](../media/showcase/product-launch.gif)](../../examples/showcase/README.md#product-launch) | [![Brand identity system](../media/showcase/brand-system.gif)](../../examples/showcase/README.md#brand-identity-system) | [![Data story](../media/showcase/data-story.gif)](../../examples/showcase/README.md#data-story) |
| [Product launch](../../examples/showcase/README.md#product-launch) | [Brand identity system](../../examples/showcase/README.md#brand-identity-system) | [Data story](../../examples/showcase/README.md#data-story) |
| [![4K launch film](../media/showcase/launch-film-4k.gif)](../../examples/showcase/README.md#4k-launch-film) | [![4K comparison reel](../media/showcase/comparison-race-4k.gif)](../../examples/showcase/README.md#4k-side-by-side-comparison-reel) | [![Vertical comparison reel](../media/showcase/comparison-split-vertical.gif)](../../examples/showcase/README.md#vertical-side-by-side-comparison-reel) |
| [4K launch film](../../examples/showcase/README.md#4k-launch-film) | [4K comparison reel](../../examples/showcase/README.md#4k-side-by-side-comparison-reel) | [Vertical comparison reel](../../examples/showcase/README.md#vertical-side-by-side-comparison-reel) |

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
