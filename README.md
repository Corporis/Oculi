<p align="center">
  <img src="app/assets/Oculi-1024.png" alt="Oculi" width="160" />
</p>

# Oculi

**Screen capture that stays on your Mac.**

Oculi lives in the menu bar. Press **⌥C** and every display freezes under a
selection you can draw, resize and nudge to the pixel. Then copy it or save it.
Offline OCR, pins, screen recording and an agent come in later milestones.

Behaviour follows [eSearch](https://github.com/xushengfeng/eSearch). Oculi is
a clean-room, native rewrite in Rust and [GPUI](https://www.gpui.rs), drawn in
the Corporis design language shared with
[Cordis](https://github.com/Corporis/Cordis) and
[Nervi](https://github.com/Corporis/Nervi).

## Capture

- **Whole screen first.** A capture opens with the whole display selected. Hover
  a window to outline it, click to take it.
- **Select.** Drag to draw a selection. Drag any of the eight handles to resize
  it, or drag inside it to move it. Arrow keys move the edge under the pointer,
  or the whole selection; hold ⌃ for 5 px steps or ⇧ for 10 px.
- **Size bar.** `x0, y0  x1, y1  w × h` sits above the selection. Click any
  number and type a value or an expression such as `800/2` or `(1920-40)*0.5`.
- **Mouse bar.** A 15 × 15 loupe follows the pointer, with its coordinates and
  colour. Right click lists the colour in HEX, RGB, HSL, HSV, HWB, LAB, LCH,
  OKLAB, OKLCH and CMYK; click one to copy it.
- **Tool bar.** Close, copy and save work today. The other tools are shown,
  disabled, until their milestone lands.
- **Every display.** Each display gets its own overlay on its own frozen image,
  at that display's scale.

| Key | Does |
|---|---|
| ⌥C | Capture (global) |
| Esc | Close |
| ⌘C · Enter · double click | Copy the selection as PNG |
| ⌘S | Save as `Oculi-YYYY-MM-DD-HH-mm-ss-S.png` (Pictures by default) |
| ⌘A | Select the whole display |
| S | Start again, with window detection |
| K | Copy the colour under the pointer |
| Right click | All colour formats |

Until OCR lands, Enter copies; in eSearch, Enter runs OCR.

## Command line

```bash
oculi --save --clipboard               # whole display under the pointer → clipboard
oculi --save --path ~/Desktop          # … → a PNG in that folder
oculi --save --path . --delay 2000     # after two seconds
oculi --capture                        # open the overlay (in the running Oculi)
```

## Build

macOS 13 or later, with Xcode installed (GPUI compiles Metal shaders).

```bash
./scripts/bundle.sh                    # build/Oculi.app, release, signed ad hoc
open build/Oculi.app
```

On first launch, macOS asks for **Screen Recording** permission. Without it, a
capture would show only the wallpaper, so Oculi opens System Settings instead.
Quit and reopen Oculi after you allow it.

```bash
python3 scripts/check.py               # fmt, clippy -D warnings, tests, crate boundaries
git config core.hooksPath .githooks    # run it before every commit
```

## Layout

```text
crates/oculi-core     selection state machine, size-bar arithmetic, colour formats; no UI toolkit
crates/oculi-capture  freeze displays and list windows (xcap); no UI toolkit
crates/oculi-ui       the GPUI overlay
app/                  menu bar, ⌥C, single instance, CLI; unsafe only in app/src/platform
spec/                 feature IDs, shortcuts, platform matrix, open questions
```

## Roadmap

1. **Capture**: done.
2. Annotation: edit bar, shapes, text, mosaic.
3. Offline OCR, shown as a text card beside the selection.
4. Pins, QR codes, image search, translation.
5. Screen recording and long capture.
6. Windows and Linux.

## License

MIT. eSearch (GPL-3.0) was read for behaviour only; none of its code, assets
or icons is copied here. See [`spec/licenses.md`](spec/licenses.md).
