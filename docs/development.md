# Developing Oculi

## Build

macOS 26 or later, with Xcode installed (GPUI compiles Metal shaders).

```bash
./scripts/bundle.sh                    # build/Oculi.app, release, signed
open build/Oculi.app
```

On first launch, macOS asks for **Screen Recording** permission. Without it, a
capture would show only the wallpaper, so Oculi opens System Settings instead.
Quit and reopen Oculi after you allow it.

`bundle.sh` signs with a code-signing certificate from your keychain, so the
permission survives rebuilds: one named `Oculi Local Signing`, else an Apple
Development one. With neither the signature is ad hoc, and after every build
macOS treats Oculi as a new app and refuses it the screen. To make one, open
Keychain Access › Certificate Assistant › Create a Certificate, with type Code
Signing.

```bash
python3 scripts/check.py               # fmt, clippy -D warnings, tests, crate boundaries
prek install                           # run it before every commit; CI runs it too
```

## Layout

```text
crates/oculi-core     selection state machine, size-bar arithmetic, colour formats; no UI toolkit
crates/oculi-capture  freeze displays and list windows (xcap); no UI toolkit
crates/oculi-render   draw markup, filters and crops into pixels; no UI toolkit
crates/oculi-plugin   what a plugin adds and is given: data only; no UI toolkit
crates/oculi-models   download, check and delete the models plugins name; no UI toolkit
crates/oculi-send     the queue that sends captures to a destination; no UI toolkit
crates/oculi-ui       the GPUI overlay, pins and markup bars
plugins/ocr           text recognition; links no UI toolkit, named only in app/src/builtins.rs
app/                  menu bar, global shortcuts, single instance, CLI; unsafe only in app/src/platform
spec/                 feature IDs, shortcuts, platform matrix, open questions
```

## Roadmap

1. **Capture**: done.
2. **Markup and pins**: done.
3. **Text recognition**: done, as a plugin. Formulas to LaTeX, then pages to Markdown.
4. QR codes, image search, translation, as plugins.
5. Screen recording and long capture.
6. Windows and Linux.

## Pictures

The README's pictures are drawn by Oculi itself, off screen:
`python3 scripts/readme_media.py` (needs Pillow). It runs
`cargo run -p oculi --features snapshot -- --snapshot <dir>`, which draws a
sample page for the screen, drives the capture overlay with real mouse and key
events (a selection step by step, markup, text read by the real recogniser),
then a pin and Settings, all as PNGs. An agent can run it on its own to see the
interface without a window or Screen Recording permission. Nothing on this Mac
is captured.
