<p align="center">
  <img src="app/assets/AppIcon.icon/Assets/mark.png" alt="" width="128" />
</p>

<h1 align="center">Oculi</h1>

<p align="center">
  <strong>Screen capture that stays on your Mac.</strong><br />
  Select to the pixel, mark it up, pin it, and pick the text right off the picture, offline.
</p>

<p align="center">
  <a href="#get-oculi">Get Oculi</a> ·
  <a href="#text-you-can-select">Text</a> ·
  <a href="#pins-that-float">Pins</a> ·
  <a href="#keyboard">Keys</a> ·
  <a href="./LICENSE">MIT</a>
</p>

<p align="center">
  <img src="docs/media/capture.gif" alt="A selection drawn around a chart, marked up with a rectangle and an arrow, then its neighbouring text read" width="100%" />
</p>

---

## One key, then exactly what you meant

Set the three global shortcuts in **Settings → General → Shortcuts**. By default, press **⌥C** from anywhere. Every display freezes under a selection you can
draw, resize and nudge to the pixel. Hover a window to take it whole. The size
bar shows exactly where you are, and takes arithmetic like `1920/2`; a loupe
follows the pointer with its colour in HEX, RGB, OKLCH and seven more formats.

<p align="center">
  <img src="docs/media/capture.png" alt="The capture overlay: a selection around a chart with its size bar, tool bar and markup tools, a rectangle and an arrow drawn on it" width="100%" />
</p>

**Mark it up** with rectangles, arrows, numbers, text, a highlighter, blur and
pixelate, and a magnifier. Shapes stay shapes, so you can pick one and change
it later, even after the capture became a pin. Then copy it, save it, or pin it.

## Text you can select

Press **O** or click **Read text** to recognise text in your selection. Drag over it
on the picture itself, as in a document, and copy what you need. It runs on
your Mac with macOS's own recogniser, or with PP-OCRv6 for more accuracy, a
31 MB download available in **Settings → Plugins → OCR**. Nothing is uploaded.

<p align="center">
  <img src="docs/media/text.png" alt="The text of a paragraph recognised in place, ready to be dragged over and copied" width="100%" />
</p>

## Pins that float

A pin keeps an image above every window while you work: the chart you are
describing, the error you are fixing, the numbers you are typing in. Pin a
selection with **⌘P**, whatever is on the clipboard with **⌥⇧V**, or a file.
Zoom it, fade it, crop it, rotate it, mark it up, or let clicks pass through it.

<p align="center">
  <img src="docs/media/pin.png" alt="A figure pinned above the page it came from" width="100%" />
</p>

## Remembers where it came from

With **Record Where Captures Come From** (on by default, off in the menu), a
capture of a browser keeps the page's address, and one of a PDF in Skim or
Preview keeps the file and the page. It goes with the image to the clipboard
and inside the saved PNG. The
address is that of the window you captured; where several lie exactly on top of
each other and their titles do not tell, it is the front one's. macOS asks once for each browser whether Oculi may read it; Settings
shows what you chose.

## Yours, and quiet

<img align="right" src="docs/media/settings.png" alt="Oculi's Settings: permissions and shortcuts" width="360" />

- **Offline.** Capture, markup and text recognition all happen on your Mac.
- **No account.** Oculi lives in the menu bar and asks nothing of you.
  Click its icon to start a capture. Right-click for Settings and other commands.
- **Models only when you ask.** Every download is made from Settings, checked against its SHA-256, and removable there.
- **Open source.** MIT, written natively in Rust with [GPUI](https://www.gpui.rs).

<br clear="right" />

## Keyboard

<details>
<summary><strong>Capture</strong></summary>

| Key | Does |
|---|---|
| ⌥C | Capture (global) |
| Esc | Close |
| O | Read the text in the selection |
| Enter · ⌘C · double click | Copy the selection as PNG |
| ⌘P | Pin the selection where it is |
| ⌘S | Save as `Oculi-YYYY-MM-DD-HH-mm-ss-S.png` (Pictures by default) |
| ⌘A | Select the whole display |
| Arrows | Move the edge under the pointer or the selection; ⌃ for 5 px, ⇧ for 10 px |
| S | Start again, with window detection |
| K | Copy the colour under the pointer |
| Right click | All colour formats |

</details>

<details>
<summary><strong>Text</strong></summary>

| Key | Does |
|---|---|
| Drag | Pick text; off the text, a drag still changes the selection |
| Double click · triple click | Pick a word · a whole row |
| ⌘A | Pick all the text |
| Enter | Copy the image and close |
| ⌘C | Copy the picked text; with none picked, the image |
| Esc | Leave the text, then the capture |

</details>

<details>
<summary><strong>Markup</strong></summary>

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

</details>

<details>
<summary><strong>Pins</strong></summary>

| Key | Does |
|---|---|
| ⌥⇧V | Pin the clipboard (global) |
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

</details>

## Get Oculi

Oculi is built from source, on macOS 26 or later with Xcode installed:

```bash
git clone https://github.com/Corporis/Oculi && cd Oculi
./scripts/bundle.sh && open build/Oculi.app
```

The first time, macOS asks for **Screen Recording** permission; allow it, then
quit and reopen Oculi. Press Return to copy the selection and close the overlay.

From the command line:

```bash
oculi --save --clipboard               # the display under the pointer, to the clipboard
oculi --save --path ~/Desktop          # … as a PNG in that folder
oculi --capture                        # open the overlay in the running Oculi
oculi --pin image.png                  # pin an image file
```

## For developers and agents

Every picture on this page is drawn by Oculi itself, off screen:
`cargo run -p oculi --features snapshot -- --snapshot <dir>` puts a sample
page where the screen would be, drives the overlay with real mouse and key
events, and reads the text with the real recogniser, so an agent can see and
check the interface without a window or Screen Recording permission.
`python3 scripts/readme_media.py` redraws this page. Building, the layout and
the roadmap are in [Developing Oculi](docs/development.md).

Behaviour follows [eSearch](https://github.com/xushengfeng/eSearch), read for
behaviour only; see [`spec/licenses.md`](spec/licenses.md). Oculi belongs to
the Corporis family with [Cordis](https://github.com/Corporis/Cordis),
[Nervi](https://github.com/Corporis/Nervi),
[Cerebri](https://github.com/Corporis/Cerebri) and
[Hepatis](https://github.com/Corporis/Hepatis).

[MIT License](./LICENSE)
