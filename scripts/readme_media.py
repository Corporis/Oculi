#!/usr/bin/env python3
"""Draws the pictures in README.md again, from the app itself.

    python3 scripts/readme_media.py            # needs Pillow (pip install pillow)

Runs `oculi --snapshot` (built with `--features snapshot`) into a temporary
folder: a sample page stands for the screen, the overlay is driven by real
mouse and key events, and the text is read by the real recogniser. Nothing on
this Mac is captured. Then writes docs/media/.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
MEDIA = ROOT / "docs" / "media"
WIDTH = 1600


def fit(image: Image.Image, width: int = WIDTH) -> Image.Image:
    image = image.convert("RGB")
    return image.resize((width, round(image.height * width / image.width)), Image.LANCZOS)


def pinned(screen: Image.Image, pin: Image.Image) -> Image.Image:
    """The pin floating over the page, with a shadow, as it does on a desktop."""
    base = screen.convert("RGBA")
    x, y = base.width - pin.width - 160, base.height - pin.height - 120
    shadow = Image.new("RGBA", base.size, (0, 0, 0, 0))
    block = Image.new("RGBA", pin.size, (0, 0, 0, 90))
    shadow.paste(block, (x + 10, y + 24))
    base = Image.alpha_composite(base, shadow.filter(ImageFilter.GaussianBlur(28)))
    base.paste(pin.convert("RGBA"), (x, y))
    return base


def main() -> int:
    MEDIA.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(
            ["cargo", "run", "--release", "-q", "-p", "oculi", "--features", "snapshot", "--", "--snapshot", tmp],
            cwd=ROOT,
            check=True,
        )
        drawn = Path(tmp)
        shot = lambda name: Image.open(drawn / f"{name}.png")
        fit(shot("markup")).save(MEDIA / "capture.png", optimize=True)
        fit(shot("text")).save(MEDIA / "text.png", optimize=True)
        fit(pinned(shot("screen"), shot("pin"))).save(MEDIA / "pin.png", optimize=True)
        shot("settings").convert("RGB").resize((720, 520), Image.LANCZOS).save(MEDIA / "settings.png", optimize=True)
        steps = sorted(drawn.glob("select-*.png"))
        frames = [fit(Image.open(f), 960) for f in steps]
        frames += [fit(shot("capture"), 960)] * 3 + [fit(shot("markup"), 960)] * 4 + [fit(shot("text"), 960)] * 4
        frames[0].save(MEDIA / "capture.gif", save_all=True, append_images=frames[1:], duration=160, loop=0, optimize=True)
    print(f"README pictures in {MEDIA.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
