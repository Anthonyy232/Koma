# Koma media

Generated images for [Koma](https://github.com/Anthonyy232/Koma), kept off `main` so it stays light: the app icon, the README hero and feature panels, the website screenshots, the social preview and the release banners. Every script takes the path of a Koma checkout of `main`, reads the logo from its `assets/`, and needs no network.

| Path | What |
| --- | --- |
| `lib.cjs` | Fonts and rendering shared by the scripts |
| `fonts/` | Figtree, under the SIL Open Font License (`fonts/OFL.txt`) |
| `readme/demo.html` | The invented desktop Koma is captured over (`?dark` for the dark one) |
| `readme/capture.cjs` | Shows the demo desktop full screen and drives Koma over it with `tools/peek`, into `readme/inputs/` |
| `readme/build.cjs` | Writes `assets/icon*.png`, `.github/readme/*.png` and `site/img/*.webp` in the checkout, and `social-preview.png` here |
| `social-preview.png` | The 1280x640 GitHub social preview, also written to `site/img/social.png` in the app checkout |
| `releases/banner.cjs` | Writes `releases/v<version>.png` from `releases/banners.json` |

## Setup

Use Node.js 24. From a Koma checkout of `main`:

```bash
git worktree add local/media media
cd local/media
npm ci && npx playwright install chromium
```

The commands below use [OxiPNG](https://github.com/oxipng/oxipng/releases/tag/v10.2.1) for lossless compression. The bundled Latin font comes from `@fontsource-variable/figtree` 6.0.0 and matches `site/fonts/figtree-latin.woff2` in the app checkout.

## Icon, README and site images, social preview

```bash
node readme/build.cjs ../..
oxipng -o 4 ../../.github/readme/*.png social-preview.png ../../site/img/social.png
```

The 256 px icon uses `assets/logo.svg`. The 16, 20, 24 and 32 px icons use `assets/logo-small.svg` to keep the gap open. `REGIONS` in the script names the part of a capture each picture shows: the hero and social preview show the whole 16:9 desktop, the feature panels and site a region of it, each whole on its stage with at least 40 px clear around it.

Commit `social-preview.png` here and the changed images on `main`. GitHub has no API for the social preview: upload `social-preview.png` in the repository settings under Social preview.

## Screenshots

Only when the interface changed. Koma pictures the real desktop, so the capture takes over the primary display for a few seconds for each scheme: it opens `readme/demo.html` full screen in Chromium, starts Koma, selects an area, draws an arrow, an ellipse, a pixelated block and a text note, and saves the display's middle 1600x1000 points as `select-<scheme>.png` and `marks-<scheme>.png`. Keep your hands off the mouse and keyboard while it runs.

```bash
(cd ../.. && bun exact.mjs windows && cargo build --manifest-path tools/peek/Cargo.toml)
node readme/capture.cjs ../.. [<left> <top>]
```

`<left> <top>` is the primary display's top left within the whole desktop, in pixels: `0 0`, the default, unless a display sits to its left or above it (`2560 0` with a 2560 px wide display on the left). The primary display must be at least 1600x1000 points. The committed inputs were taken at 125% scale, so they are 2000x1250: the hero shows them at 2 image pixels a CSS pixel and the panels at their own pixels, never enlarged. Capturing at another scale means setting `PX` in the build script to match. Pixelation's noise differs on every capture, so a new capture never matches the last one pixel for pixel.

## Release banners

```bash
node releases/banner.cjs ../.. 0.1.0 "One short highlight"
oxipng -o 4 releases/v0.1.0.png
```

That records the highlight in `releases/banners.json` and writes `releases/v0.1.0.png` (1280x640 at 2x). Without a version it redraws every banner. Commit, push, and use the raw URL in the release notes:

`https://raw.githubusercontent.com/Anthonyy232/Koma/media/releases/v0.1.0.png`
