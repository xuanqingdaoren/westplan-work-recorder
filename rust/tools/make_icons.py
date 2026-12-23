"""Generate the two application icons (PNG + multi-resolution ICO)."""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]


def rounded_gradient(size: int, start: tuple[int, int, int], end: tuple[int, int, int]) -> Image.Image:
    scale = 4
    w = size * scale
    gradient = Image.new("RGB", (w, w))
    pixels = gradient.load()
    for y in range(w):
        for x in range(w):
            t = (x / (w - 1) * 0.35 + y / (w - 1) * 0.65)
            pixels[x, y] = tuple(round(start[i] * (1 - t) + end[i] * t) for i in range(3))
    mask = Image.new("L", (w, w), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, w - 1, w - 1), radius=round(w * 0.23), fill=255)
    result = Image.new("RGBA", (w, w), (0, 0, 0, 0))
    result.paste(gradient, (0, 0), mask)
    return result


def make_recorder(size: int) -> Image.Image:
    s = size * 4
    image = rounded_gradient(s, (26, 132, 255), (8, 76, 196))
    draw = ImageDraw.Draw(image)
    # White calendar/clipboard sheet with a soft shadow.
    sheet = (int(s * 0.235), int(s * 0.235), int(s * 0.765), int(s * 0.79))
    shadow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle(
        (sheet[0], sheet[1] + int(s * 0.035), sheet[2], sheet[3] + int(s * 0.035)),
        radius=int(s * 0.085),
        fill=(4, 34, 90, 100),
    )
    shadow = shadow.filter(ImageFilter.GaussianBlur(int(s * 0.035)))
    image.alpha_composite(shadow)
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle(sheet, radius=int(s * 0.09), fill=(255, 255, 255, 255))
    # Top accent strip and binding rings.
    draw.rounded_rectangle(
        (sheet[0], sheet[1], sheet[2], int(s * 0.375)),
        radius=int(s * 0.075),
        fill=(219, 236, 255, 255),
    )
    ring_w = int(s * 0.055)
    for cx in (int(s * 0.36), int(s * 0.64)):
        draw.rounded_rectangle(
            (cx - ring_w // 2, int(s * 0.17), cx + ring_w // 2, int(s * 0.32)),
            radius=ring_w // 2,
            fill=(255, 255, 255, 255),
            outline=(8, 76, 196, 255),
            width=max(2, int(s * 0.012)),
        )
    # Three Gantt-like bars.
    for index, (left, right, color) in enumerate(
        [
            (0.33, 0.66, (8, 125, 255, 255)),
            (0.33, 0.58, (21, 149, 118, 255)),
            (0.43, 0.68, (232, 161, 56, 255)),
        ]
    ):
        y = int(s * (0.46 + index * 0.105))
        draw.rounded_rectangle(
            (int(s * left), y, int(s * right), y + int(s * 0.055)),
            radius=int(s * 0.028),
            fill=color,
        )
    return image.resize((size, size), Image.Resampling.LANCZOS)


def make_speed(size: int) -> Image.Image:
    s = size * 4
    image = rounded_gradient(s, (15, 28, 61), (34, 65, 150))
    draw = ImageDraw.Draw(image)
    cx, cy = s // 2, int(s * 0.58)
    radius = int(s * 0.30)
    # Gauge face: soft translucent disc + two race bars.
    draw.ellipse(
        (cx - radius, cy - radius, cx + radius, cy + radius),
        fill=(44, 72, 150, 255),
        outline=(160, 196, 255, 255),
        width=int(s * 0.035),
    )
    # Two contrasted horizontal timing bars inside the lower half.
    draw.rounded_rectangle(
        (int(s * 0.29), int(s * 0.45), int(s * 0.49), int(s * 0.50)),
        radius=int(s * 0.022),
        fill=(56, 189, 248, 255),
    )
    draw.rounded_rectangle(
        (int(s * 0.29), int(s * 0.54), int(s * 0.68), int(s * 0.59)),
        radius=int(s * 0.022),
        fill=(251, 146, 60, 255),
    )
    # Gauge needle sweeping from center toward upper right.
    draw.line(
        (cx, cy, int(s * 0.68), int(s * 0.33)),
        fill=(255, 255, 255, 255),
        width=int(s * 0.044),
    )
    hub = int(s * 0.058)
    draw.ellipse((cx - hub, cy - hub, cx + hub, cy + hub), fill=(255, 255, 255, 255))
    # A small green "winner" dot at the needle tip.
    dot = int(s * 0.05)
    dx, dy = int(s * 0.69), int(s * 0.315)
    draw.ellipse((dx - dot, dy - dot, dx + dot, dy + dot), fill=(74, 222, 128, 255))
    return image.resize((size, size), Image.Resampling.LANCZOS)


def save_icon(renderer, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    master = renderer(256)
    master.save(target.with_name("icon.png"))
    sizes = [16, 24, 32, 48, 64, 128, 256]
    # Render once at high resolution and let Pillow downscale for each ICO frame.
    master.save(target, format="ICO", sizes=[(s, s) for s in sizes])


if __name__ == "__main__":
    save_icon(make_recorder, ROOT / "apps" / "recorder" / "assets" / "icon.ico")
    save_icon(make_speed, ROOT / "apps" / "speed-compare" / "assets" / "icon.ico")
    print("icons written")
