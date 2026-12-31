# Working on Koma

A screenshot tool for Windows, written in Exact contract files with Rust for the pixels.

`scripts\setup.ps1` checks out the Exact 3 commit in `exact3.commit`. `scripts\check.ps1` runs the Windows compatibility check, hostless journeys and Rust checks. `scripts\build.ps1` builds and verifies `dist-windows\Koma.exe` with the version from `app.json`.

- Run `prek run --all-files` to check tracked files and run Ruff. Run `cargo fmt` in the root and in `tools/peek`. For app and test contracts, load `. ./scripts/native.ps1` and run `Invoke-Exact fmt <file>`. Module declarations use a separate grammar.
- Run `prek run actionlint --all-files` to check workflow syntax and expressions. Run `ruby .github/check-workflows.rb` to check job timeouts and action pins.
- Pushing, amending and force-pushing are allowed. Ask before publishing a release or submitting to a store.
- The README is for users: update it only for a feature big enough that they would care.
- Koma pictures whatever is on screen. Run it over invented content when capturing for docs, never the owner's windows.

## Windows verification

Run `cargo bench --locked --bench editor` for synthetic 1080p and 4K captures. It measures CPU time through recording the GPU commands. Use `bun scripts/benchmark.mjs` for hostless journey timings.

On a synthetic Windows desktop, check the portable build against [the migration checklist](https://github.com/Anthonyy232/Koma/issues/15). The hostless tests drive buttons. Check the tool keys, both redo chords, Tab, the arrow keys and right-click in the running app. With the text field focused, check that Ctrl+Z edits text, Ctrl+S leaves the capture open and Escape cancels only the text.

For [text placement](https://github.com/Anthonyy232/Koma/issues/8), type `Ink` over a solid colour. Compare the bounds of the letters relative to the selection before Enter, after Enter and in the saved PNG. Exclude the caret and field border. The field and canvas can shade edge pixels differently.

## Release notes

Open with the release banner. If users need to act before updating, put a bold **Before updating** notice immediately below it with the steps and what happens if they skip them.

Use only the sections `### New`, `### Improved` and `### Fixed` that have changes. Write one line per change from the user's perspective. Finish with install links and a **Full changelog** comparison with the previous release.
