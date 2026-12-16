# Oculi

Screen capture with offline OCR and pins, native on Rust + GPUI. Behaviour
follows eSearch (GPL-3.0, read for behaviour only — never copy its code or
icons; Oculi is MIT). Look follows the Figma file "Oculi—draft" and the
Corporis design language (`cordis-ui` tokens).

## Layout
- `crates/oculi-core` — no UI toolkit: selection state machine, size-bar
  arithmetic, colour formats, file names. Unit-tested.
- `crates/oculi-capture` — freeze displays and list windows (xcap). No gpui.
- `crates/oculi-ui` — the GPUI overlay.
- `app/` — menu bar, ⌥C, single instance, CLI. `unsafe` only in `app/src/platform/`.
- `spec/` — feature IDs, parity, shortcuts, unresolved questions.

## Rules
- `python3 scripts/check.py` passes before every commit (`prek install`, once per clone; CI runs the same hooks).
- GPUI stays on zed tag v1.32.0, the same as Cordis.
- No empty crates; a crate appears when it has work.
- Commit to `dev`; ask before pushing or creating the GitHub repo.
