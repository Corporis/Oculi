<p align="center">
  <img src="app/assets/AppIcon.icon/Assets/mark.png" alt="Oculi" width="160" />
</p>

# Oculi

**Screen capture that stays on your Mac.**

Oculi lives in the menu bar. Press **⌥C** and every display freezes under a
selection you can draw, resize and nudge to the pixel. Mark it up, then copy
it, save it, pin it above your other windows, or pick the text right on it.
Screen recording and an agent come in later milestones.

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
- **Markup.** The edit bar sits beside the selection; see [Markup](#markup).
- **Tool bar.** Close, text recognition, pin, copy and save work today. The other tools are
  shown, disabled, until their milestone lands.
- **Every display.** Each display gets its own overlay on its own frozen image,
  at that display's scale.

| Key | Does |
|---|---|
| ⌥C | Capture (global) |
| Esc | Close |
| Enter | Read the text in the selection; see [Text](#text) |
| ⌘C · double click | Copy the selection as PNG |
| ⌘P | Pin the selection where it is |
| ⌘D | Send to Cerebri, once connected |
| ⌘S | Save as `Oculi-YYYY-MM-DD-HH-mm-ss-S.png` (Pictures by default) |
| ⌘A | Select the whole display |
| S | Start again, with window detection |
| K | Copy the colour under the pointer |
| Right click | All colour formats |

## Text

Press **Enter** and the text in the selection becomes text: drag over it on the
picture itself, as in a document. Everything runs on your Mac.

| Key | Does |
|---|---|
| Drag | Pick text; off the text, a drag still changes the selection |
| Double click · triple click | Pick a word · a whole row |
| ⌘A | Pick all the text |
| Enter | Copy the picked text, or all of it, and close |
| ⌘C | Copy the picked text; with none picked, the image |
| Esc | Leave the text, then the capture |

macOS's own recogniser reads by default. Settings, in the menu bar menu, offers a
more accurate one, PP-OCRv6: a 31 MB download, made only when you click it, and
removed from the same place. `spec/ocr.md` has the measurements. The first time
Oculi starts, macOS prepares its recogniser in the background for up to a minute.

## Pins

A pin is an image that floats above every window. Pin a selection with ⌘P,
the clipboard with ⌥V (an image, an image file, or text as a card), or a file
with `oculi --pin <file>`. Point at a pin for its markup, copy, save and close
buttons; right click for everything else, including crop, invert, grayscale,
shadow and click-through.

| Key | Does |
|---|---|
| ⌥V | Pin the clipboard (global) |
| ⌥H | Hide or show every pin (global) |
| Drag | Move |
| Wheel · + / - | Zoom; 0 is 100% |
| ⌃ wheel · ⌃+ / ⌃- | Opacity |
| Space, or a tool's key | Mark up |
| 1 / 2 · 3 / 4 | Rotate left / right · flip horizontally / vertically |
| Double click | Thumbnail |
| ⇧ click | Select several, to act on together |
| ⌘C · ⌘S | Copy · save, as shown |
| Esc · ⌘W | Close |

## Markup

The same tools work in a capture and on a pin. Shapes stay objects: pick one
to move, restyle or delete it, even after the capture became a pin.

| Key | Tool | Key | Tool |
|---|---|---|---|
| V | Select | X | Mosaic |
| R | Rectangle | B | Blur |
| E | Ellipse | T | Text |
| L | Line | N | Number |
| A | Arrow | G | Magnifier |
| P | Pen | D | Eraser |
| M | Marker | | |

⌘Z undoes, ⇧⌘Z redoes, ⌫ deletes the picked shape, Esc finishes.

## Cerebri

Cerebri is a separate app that keeps
captures and finds them again by the text in them. Oculi does not need it, and
shows nothing of it in a capture until you connect the two:

1. In Cerebri, open Settings, create a token for Oculi and press **Copy Connection**.
2. In Oculi's menu, choose **Cerebri › Connect from Clipboard**.

From then on every capture you copy, save or pin is also sent to Cerebri, into
the folder of its day. You can turn that off and send single captures with ⌘D.
When Cerebri is not running, captures wait in
`~/Library/Application Support/Oculi/outbox` and are sent later. The names of
the app and window are sent only if you turn that on. Copying only the text of a capture sends nothing.

Oculi uses Cerebri's public API and nothing else.

## Command line

```bash
oculi --save --clipboard               # whole display under the pointer → clipboard
oculi --save --path ~/Desktop          # … → a PNG in that folder
oculi --save --path . --delay 2000     # after two seconds
oculi --capture                        # open the overlay (in the running Oculi)
oculi --pin image.png                  # pin an image file at the pointer
```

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

## License

MIT. eSearch (GPL-3.0) was read for behaviour only; none of its code, assets
or icons is copied here. See [`spec/licenses.md`](spec/licenses.md).
