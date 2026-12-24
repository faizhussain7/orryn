import math
import re
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
FONTS = ROOT / "assets" / "fonts"
MARK = ROOT / "assets" / "orryn-mark.svg"

CARD = "#161617"
DESK = "#1F1F21"
TEXT = "#F2F2F0"
MUTED = "#8F8F8C"
ACCENT = "#E5A446"
PLATE = "#7A756D"
SMOOTH = 4

WINDOW = (660, 420)
ICONS = ((170, 205), (490, 205))
WIZARD = ((202, 386), (336, 643), (430, 824), (534, 1022))
CORNER = (58, 97, 124, 159)


def strokes():
    for path in re.findall(r'<path d="([^"]+)"', MARK.read_text()):
        points = []
        for kind, numbers in re.findall(r"([MLQ])([^MLQ]+)", path):
            values = [float(n) for n in re.findall(r"-?[\d.]+", numbers)]
            pairs = list(zip(values[::2], values[1::2]))
            if kind == "Q":
                (sx, sy), (cx, cy), (ex, ey) = points[-1], *pairs
                for step in range(1, 17):
                    t = step / 16
                    a, b, c = (1 - t) ** 2, 2 * t * (1 - t), t * t
                    points.append((a * sx + b * cx + c * ex, a * sy + b * cy + c * ey))
            else:
                points.extend(pairs)
        yield points


class Sheet:
    def __init__(self, width, height, scale, fill):
        self.scale = scale * SMOOTH
        self.size = (round(width * scale), round(height * scale))
        self.image = Image.new("RGBA", (self.size[0] * SMOOTH, self.size[1] * SMOOTH), fill)
        self.draw = ImageDraw.Draw(self.image)

    def line(self, points, width, color):
        points = [(x * self.scale, y * self.scale) for x, y in points]
        width *= self.scale
        self.draw.line(points, fill=color, width=round(width), joint="curve")
        for x, y in points:
            half = width / 2
            self.draw.ellipse((x - half, y - half, x + half, y + half), fill=color)

    def mark(self, x, y, size, color):
        unit = size / 24
        for points in strokes():
            self.line([(x + px * unit, y + py * unit) for px, py in points], 1.9 * unit, color)

    def pill(self, x, y, width, height, color):
        box = [v * self.scale for v in (x - width / 2, y - height / 2, x + width / 2, y + height / 2)]
        self.draw.rounded_rectangle(box, radius=min(width, height) * self.scale / 2, fill=color)

    def text(self, x, y, words, font, size, color, anchor="ma"):
        face = ImageFont.truetype(str(FONTS / font), round(size * self.scale))
        self.draw.text((x * self.scale, y * self.scale), words, font=face, fill=color, anchor=anchor)

    def save(self, path):
        path.parent.mkdir(parents=True, exist_ok=True)
        image = self.image.resize(self.size, Image.Resampling.LANCZOS)
        if image.getextrema()[3][0] == 255:
            image = image.convert("RGB")
        image.save(path, optimize=True)


def shade(color, amount, under):
    low, high = (tuple(int(c[i : i + 2], 16) for i in (1, 3, 5)) for c in (under, color))
    return tuple(round(a + (b - a) * amount) for a, b in zip(low, high))


def wave(sheet, left, right, middle, gap, tall, width):
    bars = round((right - left) / gap)
    for bar in range(bars + 1):
        along = bar / bars
        height = 5 + tall * abs(math.sin(along * math.pi * 2.5)) * (0.45 + 0.55 * along)
        sheet.pill(left + bar * gap, middle, width, height, shade(ACCENT, 0.25 + 0.75 * along, DESK))


def disk(scale, path):
    sheet = Sheet(*WINDOW, scale, DESK)
    (left, middle), (right, _) = ICONS
    sheet.text(WINDOW[0] / 2, 46, "Drag Orryn into Applications", "Marcellus-Regular.ttf", 28, TEXT)
    wave(sheet, left + 92, right - 104, middle, 8, 22, 3)
    tip = right - 84
    sheet.line([(tip - 7, middle - 8), (tip + 1, middle), (tip - 7, middle + 8)], 3, ACCENT)
    for x, width in ((left, 78), (right, 116)):
        sheet.pill(x, middle + 79, width, 30, PLATE)
    sheet.text(WINDOW[0] / 2, 344, "First time you open it", "Inter-Medium.ttf", 12, TEXT)
    sheet.text(
        WINDOW[0] / 2,
        362,
        "If your Mac stops it, go to System Settings, Privacy & Security, then Open Anyway",
        "Inter-Regular.ttf",
        12,
        MUTED,
    )
    sheet.save(path)


def wizard(width, height, path):
    scale = width / 164
    sheet = Sheet(164, height / scale, scale, CARD)
    sheet.mark(-62, 118, 288, shade(ACCENT, 0.16, CARD))
    sheet.mark(22, 26, 34, ACCENT)
    sheet.text(24, 70, "Orryn", "Marcellus-Regular.ttf", 27, TEXT, "la")
    sheet.text(24, 106, "Your private AI", "Inter-Regular.ttf", 10.5, "#B5B5B2", "la")
    sheet.save(path)


def corner(size, path):
    sheet = Sheet(58, 58, size / 58, (0, 0, 0, 0))
    sheet.mark(11, 11, 36, ACCENT)
    sheet.save(path)


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "packaging"
    disk(1, out / "macos" / "background.png")
    disk(2, out / "macos" / "background@2x.png")
    for width, height in WIZARD:
        wizard(width, height, out / "windows" / f"wizard-{width}.png")
    for size in CORNER:
        corner(size, out / "windows" / f"corner-{size}.png")


main()
