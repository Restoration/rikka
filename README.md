<img src="assets/icon.svg" alt="" width="96" align="right">

# Rikka (六花)

A simple photo collage editor written in Rust (egui + tiny-skia).
Pick a template, drop in your photos, adjust positions and borders, and export to PNG or JPEG.

![Screenshot of Rikka](docs/screenshot.png)

## Features

- Layout templates for 1 to 9 photos. Cell boundaries can be dragged freely
- Add photos with the file picker, drag and drop, or command-line arguments
  (JPEG / PNG / WebP / GIF / BMP / TIFF)
- Pan and zoom inside a cell, and swap cells with each other
- Canvas aspect ratio (1:1, 4:5, 3:4, 2:3, 9:16, 4:3, 3:2, 16:9), spacing, margin, corner rounding, and background color
- High-quality export downscaled from the original images (PNG / JPEG, with a chosen long-side pixel size)
- Undo / redo
- English and Japanese UI

## Running

Requires [Nix](https://nixos.org/) with flakes enabled.

```sh
nix run .                          # launch
nix run . -- photo1.jpg photo2.jpg # load photos given as arguments
nix build                          # ./result/bin/rikka
nix develop -c cargo run           # development
```

Installing it, for example with `nix profile install .`, adds Rikka to your application launcher with its icon.

## Usage

### Photo list (left)

| Action | Result |
| --- | --- |
| "+ Add" / drop files | Add photos and place them in empty cells in order |
| Click a thumbnail | Place it in the selected cell (or the first empty cell if none is selected) |
| × shown on hover / right-click → "Remove from list" | Remove the photo from the list (cells that used it become empty) |

### Canvas (center)

| Action | Result |
| --- | --- |
| Click an empty cell | Choose a file and place it in that cell |
| Click a cell | Select the cell |
| Drag inside a cell | Move the photo within the cell |
| Drag out of a cell | Swap with another cell |
| Wheel / pinch | Zoom |
| Drag a boundary | Resize cells |
| × shown at the top right on hover / `Delete` / `Backspace` | Remove the photo from the cell (it stays in the list) |

### Other

| Action | Result |
| --- | --- |
| `Ctrl+Z` | Undo |
| `Ctrl+Shift+Z` / `Ctrl+Y` | Redo |

Undo and redo are also available as buttons at the bottom left.
The right panel holds the canvas settings, adjustments for the selected cell, and export.

## Language

The UI is in English by default. Use the selector at the bottom right to switch between English and
日本語 (Japanese). The choice is saved to `$XDG_CONFIG_HOME/rikka/lang` (usually `~/.config/rikka/lang`)
and restored on the next launch. Setting `RIKKA_LANG=en` or `RIKKA_LANG=ja` overrides the saved choice.

Japanese text needs a CJK font. The Nix package bundles one; otherwise it is found with `fc-match`,
or you can point `RIKKA_CJK_FONT` at a font file.

## Display backend on Linux

To receive file drag and drop, Rikka starts on X11 (XWayland) whenever X11 is available,
because the Wayland backend of winit 0.30 does not support file drops yet.
Set `RIKKA_BACKEND=wayland` to run on native Wayland instead; drag and drop will not work in that case.

## Code layout

- `src/layout.rs` Layout as a tree of horizontal and vertical splits; computes cell rectangles and dividers
- `src/templates.rs` Templates for 1 to 9 photos
- `src/doc.rs` Document model and rendering (shared by preview and export; export uses Lanczos3 from the full-size images)
- `src/app.rs` UI and the undo / redo history
- `src/i18n.rs` UI language and all user-visible strings (English / Japanese)
- `src/fonts.rs` Loads the Japanese font
- `src/main.rs` Window setup and startup
- `assets/icon.svg` Icon (`icon.png` is exported from it with `rsvg-convert`)

## License

[MIT](LICENSE)
