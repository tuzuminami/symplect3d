# Figure style

Every figure in the README and in the guide is one of two things: a photograph-like render, or a **plate**, a drawing computed from the code. All plates are made by one script and share the rules below. The one exception is the sheet of `scripts/sound_sheet.py`, which the guide shows as the tool writes it.

```bash
python3 docs/figures/build.py --plates-only   # the plates
python3 docs/figures/build.py                 # the plates and the seven stages
```

## Truth first

- Curves, contours, circles and meshes come from the public API. `examples/figure_data.rs` writes them to JSON, and `plates.py` only draws them. Do not trace a curve by hand.
- When the code does something less impressive than the textbook, draw what the code does.

## Color

The palette is taken from the cover: the orange and the blue-gray of an evening sky, the white of foam and the gray of Clay.

| Role | Light | Dark |
|---|---|---|
| Ground | `#F5F2EC` | `#14161D` |
| Ink | `#22242C` | `#EDE8DF` |
| Secondary text | `#65646A` | `#A3A0A3` |
| Hairline | `#CFC8BB` | `#393C49` |
| Ember, first data color | `#C2571F` | `#DB7A35` |
| Slate, second data color | `#2C6BA6` | `#4A8CC9` |
| Clay, reference data | `#A9A59D` | `#77747A` |
| Solid bodies | `#2B2E45` | `#C9C4BB` |

- Use at most two data colors in a plate. Tell further series apart by dash pattern or by gray, and label every line directly. Color is never the only difference.
- The ground is opaque, so a plate stays readable when the theme of GitHub and the setting of the system disagree.

## Type and line

- Labels: Helvetica Neue, Helvetica, Arial. Symbols of a formula: Georgia italic. Names from the code: monospace. SVG files loaded through `<img>` cannot use web fonts, so plates name system fonts only.
- Sizes: 13 to 22 px at the size of the drawing. Keep words in a plate few and in English, because all three languages share it. Sentences belong in the caption.
- Weights: data 2.2 to 2.8 px, outlines 1.5 px, grid and contours 1 px.

## Layout

- Each plate exists four times: `NAME-light.svg`, `NAME-dark.svg` (1000 px wide) and `NAME-narrow-light.svg`, `NAME-narrow-dark.svg` (400 px wide, stacked) for phones.
- Margins are 28 px, or 20 px on the narrow version. Corners are square. No frames, shadows or gradients that carry no data.
- Embed a plate with four sources in this order: narrow and dark, narrow, dark, light.

```html
<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/march-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/images/plates/march-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/march-dark.svg">
  <img src="docs/images/plates/march-light.svg" width="100%" alt="What the plate shows, in the language of the page">
</picture>
```

## Captions and photographs

- Order: picture, one plain sentence, then the formula and the place in the code.
- Say where every render comes from. Never present a work made elsewhere as output of this repository.
- Lettering on photographs is Rubik, the variable font shipped with OpenCV 5.
- Photographs are JPEG or WebP without metadata, at most 3 MB each and 12 MB in total. The gallery is counted separately.
- Motion is slow, loops, and has a still for `prefers-reduced-motion`.
