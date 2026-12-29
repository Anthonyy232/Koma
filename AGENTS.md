# Working on Koma

A screenshot tool for Windows, written in Exact contract files with Rust for the pixels.

`scripts\setup.ps1` fetches Exact, `scripts\check.ps1` checks the app, and `scripts\build.ps1` builds `dist-windows\Koma.exe` with the version from `app.json`.

- CI runs `ruby .github/check-workflows.rb` to check job timeouts and action pins.
- Pushing, amending and force-pushing are allowed. Ask before publishing a release or submitting to a store.
- The README is for users: update it only for a feature big enough that they would care.
- Koma pictures whatever is on screen. Run it over invented content when capturing for docs, never the owner's windows.

## Release notes

Open with the release banner. If users need to act before updating, put a bold **Before updating** notice immediately below it with the steps and what happens if they skip them.

Use only the sections `### New`, `### Improved` and `### Fixed` that have changes. Write one line per change from the user's perspective. Finish with install links and a **Full changelog** comparison with the previous release.
