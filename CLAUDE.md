# Oculi

Screen capture with offline OCR and pins, native on Rust + GPUI. Behaviour
follows eSearch (GPL-3.0, read for behaviour only — never copy its code or
icons; Oculi is MIT). Look follows the Figma file "Oculi—draft" and the
Corporis design language (`cordis-ui` tokens).

## Layout
- `crates/oculi-core` — no UI toolkit: selection state machine, size-bar
  arithmetic, colour formats, file names. Unit-tested.
- `crates/oculi-capture` — freeze displays and list windows (xcap). No gpui.
- `crates/oculi-plugin` — the contract with plugins: data only, no gpui.
- `crates/oculi-models` — download, check and delete models. No gpui.
- `crates/oculi-ui` — the GPUI overlay, pins and Settings. Settings follows Nervi's
  (`crates/nervi-macos-surface/src/settings`): same sizes, colours and controls.
- `plugins/*` — built-in plugins. No gpui; Oculi draws what they return.
- `crates/oculi-send` — destination, Keychain, queue on disk. No gpui, no Cerebri crates; `tests/fixtures` are copies of Cerebri's `spec/fixtures`.
- `app/` — menu bar, ⌥C, single instance, CLI. `unsafe` only in `app/src/platform/`.
- `spec/` — feature IDs, parity, shortcuts, unresolved questions.

## Rules
- Interface text is English: Title Case in menus and buttons, sentence case elsewhere.
- `python3 scripts/check.py` passes before every commit (`prek install`, once per clone; CI runs the same hooks).
- GPUI stays on zed tag v1.32.0, the same as Cordis.
- Recognition and other work on the pixels is a plugin. `app/src/builtins.rs` is the
  only file that names one. Each run is a child process (`app/src/worker.rs`).
- Models are never bundled and never fetched unasked; only Settings offers them; each file has a SHA-256.
- No empty crates; a crate appears when it has work.
- Commit to `dev`; ask before pushing or creating the GitHub repo.
