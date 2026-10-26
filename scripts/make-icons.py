"""Generate NAVIG Harness app icons.

The mark is original: a graphite plate, a matching pair of square brackets (a harness that holds
something), and three stacked accent dots (the instances it manages). It is drawn at 4x and
downsampled so the 32 px tray/shortcut size stays clean.

Run with the bundled Python distribution: `python scripts/make-icons.py`.
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
ICONS = ROOT / "src-tauri" / "icons"

PLATE = (14, 15, 19, 255)        # #0E0F13
HAIRLINE = (38, 42, 51, 255)     # #262A33
BRACKET = (232, 234, 237, 255)   # #E8EAED
ACCENT = (76, 141, 255, 255)     # #4C8DFF

S = 1024  # supersampled canvas


def rounded_plate(size: int) -> Image.Image:
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    inset = size * 0.055
    radius = size * 0.22
    draw.rounded_rectangle(
        [inset, inset, size - inset, size - inset],
        radius=radius,
        fill=PLATE,
        outline=HAIRLINE,
        width=max(2, int(size * 0.012)),
    )
    return image


def draw_mark(size: int) -> Image.Image:
    image = rounded_plate(size)
    draw = ImageDraw.Draw(image)

    # Brackets: two vertical strokes with short horizontal arms. Square ends keep the mark
    # crisp at 32 px (rounded caps read as parentheses instead of a harness).
    stroke = int(size * 0.050)
    arm = size * 0.125
    top = size * 0.295
    bottom = size * 0.705
    left = size * 0.255
    right = size * 0.745

    for x, direction in ((left, 1), (right, -1)):
        draw.rectangle(
            [x - stroke / 2, top, x + stroke / 2, bottom],
            fill=BRACKET,
        )
        for y in (top, bottom):
            y0 = y if y == top else y - stroke
            x0, x1 = (x - stroke / 2, x + direction * arm)
            draw.rectangle(
                [min(x0, x1), y0, max(x0, x1), y0 + stroke],
                fill=BRACKET,
            )

    # Three stacked instance dots between the brackets.
    dot = size * 0.048
    gap = size * 0.098
    centre = size * 0.5
    for index, alpha in enumerate((255, 190, 140)):
        offset = (index - 1) * gap
        colour = ACCENT[:3] + (alpha,)
        draw.ellipse(
            [centre - dot, centre + offset - dot, centre + dot, centre + offset + dot],
            fill=colour,
        )
    return image


def main() -> None:
    ICONS.mkdir(parents=True, exist_ok=True)
    master = draw_mark(S)
    sizes = {"32x32.png": 32, "128x128.png": 128, "128x128@2x.png": 256, "icon.png": 512}
    for name, size in sizes.items():
        master.resize((size, size), Image.LANCZOS).save(ICONS / name)
    # Windows icon with the sizes Explorer, the taskbar and the installer ask for.
    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    master.resize((256, 256), Image.LANCZOS).save(
        ICONS / "icon.ico", sizes=ico_sizes
    )
    print("wrote", ", ".join(sorted(p.name for p in ICONS.glob("*"))))


if __name__ == "__main__":
    main()
