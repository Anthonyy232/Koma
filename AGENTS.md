# Working on Koma

A screenshot tool for Windows, written in Exact contract files with Rust for the pixels.

`scripts\setup.ps1` fetches Exact, `scripts\check.ps1` runs every check, and `scripts\build.ps1` builds `dist-windows\Koma.exe` with the version from `app.json`.

- Pushing, amending and force-pushing are allowed. Ask before publishing a release or submitting to a store.
- The README is for users: update it only for a feature big enough that they would care.
- Koma pictures whatever is on screen. Run it over invented content when capturing for docs, never the owner's windows.
