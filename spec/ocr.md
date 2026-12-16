# Text recognition, measured

2026-12-16 and 17, Apple silicon, macOS 26, release build of `Oculi.app`, each
page read in a fresh `oculi --run-plugin` process. Pages: 11 web pages as
captured, 2200 × 1400 (English, simplified and traditional Chinese, Japanese,
code). Truth: the pages' own text.

| | F1 by character | fragments exactly right | a page | peak memory |
|---|---|---|---|---|
| macOS (Vision) | 0.913 | 87.8% | 0.4–0.8 s | 136–168 MB |
| PP-OCRv6 small | 0.940 | 93.4% | 0.6–1.1 s | 234–296 MB |

F1 leaves out the code page, whose truth text is incomplete. Times include
starting the process and loading the model.

PP-OCRv6 tiny (6 MB) was measured and left out: 79.3% exactly right, 3.6% in
Japanese.

## What the settings are for

- **A process for each run.** In one process ONNX Runtime kept about 400 MB
  after the model was dropped.
- **PP-OCRv6 one line at a time.** In batches every line is padded to the
  longest; on these pages that took twice as long, with the same text.
- **Vision with fixed languages, Chinese first.** Left to detect the language it
  is a little better (89.6%), but takes icons for other scripts and compiles a
  model for each, 20 s a time. English first reads Chinese as nonsense.
- **Vision made ready at start.** The first use by an app, after an install or a
  macOS update, compiled for 14 to 41 s; after that a start costs 0.2 s.
