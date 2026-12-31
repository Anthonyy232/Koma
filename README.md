<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/hero-dark.png">
  <img src=".github/readme/hero-light.png" alt="Koma: your screen, framed. A selected area of a desktop with an arrow, an ellipse, a text note and a pixelated block drawn on it, and Koma's toolbar below.">
</picture>

<p align="center">
  <a href="https://github.com/Anthonyy232/Koma/releases/latest"><img src="https://img.shields.io/github/v/release/Anthonyy232/Koma?style=flat-square" alt="Latest release"></a>
  <a href="https://github.com/Anthonyy232/Koma/releases"><img src="https://img.shields.io/github/downloads/Anthonyy232/Koma/total?style=flat-square" alt="Total downloads"></a>
  <a href="https://github.com/Anthonyy232/Koma/actions/workflows/checks.yml"><img src="https://img.shields.io/github/actions/workflow/status/Anthonyy232/Koma/checks.yml?style=flat-square&label=CI" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Anthonyy232/Koma?style=flat-square" alt="License"></a>
</p>

<p align="center">
  <a href="https://github.com/Anthonyy232/Koma/releases/latest/download/Koma.exe"><img src="https://img.shields.io/badge/Download%20Koma.exe-111111?style=for-the-badge&logo=github&logoColor=white" alt="Download Koma.exe"></a>
  <a href="https://anthonyy232.github.io/Koma/"><img src="https://img.shields.io/badge/Website-111111?style=for-the-badge" alt="Website"></a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/feature-select-dark.png">
  <img src=".github/readme/feature-select-light.png" alt="01. Freeze, then frame. The corner of an area selected on a frozen desktop, with its handles and its size in pixels.">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/feature-marks-dark.png">
  <img src=".github/readme/feature-marks-light.png" alt="02. Say it on the picture. An arrow and a text note drawn in red on a map.">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/feature-pixelate-dark.png">
  <img src=".github/readme/feature-pixelate-light.png" alt="03. Pixelate details. A door code and a Wi-Fi password covered by pixelated blocks.">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/feature-deliver-dark.png">
  <img src=".github/readme/feature-deliver-light.png" alt="04. Out in one key. Koma's toolbar under the selected area: colours, weights, undo, redo, cancel, save and a Copy button.">
</picture>

## Taking a screenshot

Press PrtSc and every display freezes, so menus and tooltips stay as they were. Starting Koma, or opening it again while it is running, also starts a capture. Then:

- **Drag** anywhere to select an area. Its size in pixels shows at the corner.
- **Drag an edge or a corner** to resize it, or drag inside it with the Move tool to shift it.
- **Drag outside it** to start over. Once you have drawn on the picture, a press outside does nothing, so a slip can't lose your marks.
- With no area selected, Copy and Save take the whole desktop.

## Drawing

| Key | Tool                          |
| :-: | ----------------------------- |
| `V` | Move the selection            |
| `P` | Pen                           |
| `L` | Line                          |
| `A` | Arrow                         |
| `R` | Rectangle                     |
| `E` | Ellipse                       |
| `T` | Text: click, type, then Enter |
| `X` | Pixelate                      |

The toolbar has six colours (red, yellow, green, blue, black and white) and three weights, which also set the size of text. `Ctrl+Z` undoes the last mark, and `Ctrl+Shift+Z` or `Ctrl+Y` brings it back.

Koma colours each block from an area wider than a letter and adds fresh noise to each capture. Crop out anything that must stay private.

## Copying and saving

| Key                 | Action                                         |
| ------------------- | ---------------------------------------------- |
| `Enter` or `Ctrl+C` | Copy the picture to the clipboard              |
| `Ctrl+S`            | Save it to your Screenshots folder             |
| `Esc`               | Cancel the capture, or the text you are typing |

Saved pictures are PNG files named the way Windows names its own, such as `Screenshot 2026-11-11 142307.png`. The frozen pictures of your desktop are deleted as soon as the capture ends.

## Install

Download [Koma.exe](https://github.com/Anthonyy232/Koma/releases/latest/download/Koma.exe), put it wherever you keep programs, and run it. There is nothing to install, no account, and it never touches the network. Koma needs 64-bit Windows 10 or 11 and a graphics driver with Vulkan support.

Koma isn't code-signed, so Windows SmartScreen may warn the first time: choose **More info**, then **Run anyway**.

It lives in the notification area. Its menu there has **Start at login** and **Exit**.

## Building from source

On Windows, install Git, Rust with rustup, Bun 1.4.5 or later, the Visual Studio C++ build tools and SPIRV-Tools 2025.1 or later. Put `spirv-val` on PATH or set `EXACT_SPIRV_VAL` to its full path. From the repo root, run `scripts\setup.ps1` once, `scripts\check.ps1` to check the app, and `scripts\build.ps1` to create and verify `dist-windows\Koma.exe`.

### If PrtSc opens Snipping Tool instead

Windows keeps PrtSc for its own Snipping Tool until you tell it otherwise, and Koma says so when that happens. In Windows Settings, go to **Accessibility**, then **Keyboard**, and turn off **Use the Print screen key to open screen capture**. If another app holds the key, Koma tells you that too.

## Feedback

Report bugs in [issues](https://github.com/Anthonyy232/Koma/issues) and suggest features in [Discussions](https://github.com/Anthonyy232/Koma/discussions).

## License

Copyright (c) 2026 Anthony La.

Koma is free software, licensed under the [GNU General Public License v3.0](LICENSE) only, and comes with no warranty.

Koma is built on [Exact](https://github.com/expo/exact) by Expo, which is under the MIT License.
