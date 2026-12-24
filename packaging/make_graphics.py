"""Generates the program icon and installer graphics for FindCraft.

Run in the repo folder:  python packaging/make_graphics.py
Output: packaging/findcraft.ico and packaging/wizard-*.bmp
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

P = Path(__file__).resolve().parent
BG_TOP, BG_BOT = (33, 36, 43), (16, 18, 22)
ACCENT, BLUE, AMBER = (32, 201, 172), (90, 160, 255), (240, 170, 60)
TEXT, MUTED = (230, 237, 243), (139, 152, 165)


def gradient(size, top, bot):
    w, h = size
    img = Image.new("RGB", size, top)
    d = ImageDraw.Draw(img)
    for y in range(h):
        t = y / max(1, h - 1)
        d.line([(0, y), (w, y)], fill=tuple(int(top[i] + (bot[i] - top[i]) * t) for i in range(3)))
    return img


def mark(img, x, y, s):
    """Logo mark: magnifier over text lines, one line is the hit."""
    k = 4
    big = Image.new("RGBA", (s * k, s * k), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    n = s * k
    w = n // 11
    for i, (len_, col) in enumerate([(0.62, MUTED), (0.42, ACCENT), (0.62, MUTED)]):
        yy = int(n * (0.27 + i * 0.15))
        d.rounded_rectangle([int(n * 0.40 - n * len_ / 2.6), yy - w // 3, int(n * 0.40 + n * len_ / 2.6), yy + w // 3], radius=w // 3, fill=col)
    r = int(n * 0.38)
    c = int(n * 0.41)
    d.ellipse([c - r, c - r, c + r, c + r], outline=ACCENT, width=w)
    a = int(c + r * 0.74)
    d.line([(a, a), (int(n * 0.93), int(n * 0.93))], fill=BLUE, width=int(w * 1.5))
    q = int(w * 0.75)
    e = int(n * 0.93)
    d.ellipse([e - q, e - q, e + q, e + q], fill=BLUE)
    big = big.resize((s, s), Image.LANCZOS)
    img.paste(big, (x, y), big)


def icon(px):
    s = 1024
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bg = gradient((s, s), BG_TOP, BG_BOT).convert("RGBA")
    m = Image.new("L", (s, s), 0)
    ImageDraw.Draw(m).rounded_rectangle([24, 24, s - 24, s - 24], radius=200, fill=255)
    img.paste(bg, (0, 0), m)
    mark(img, 230, 230, 564)
    return img.resize((px, px), Image.LANCZOS)


def font(sz, bold=True):
    for n in ("segoeuib.ttf" if bold else "segoeui.ttf", "arialbd.ttf" if bold else "arial.ttf"):
        try:
            return ImageFont.truetype(n, sz)
        except OSError:
            pass
    return ImageFont.load_default()


def large(scale):
    w, h = 164 * scale, 314 * scale
    img = gradient((w, h), BG_TOP, BG_BOT)
    mark(img, 32 * scale, 40 * scale, 100 * scale)
    d = ImageDraw.Draw(img)
    d.text((w // 2, 175 * scale), "FindCraft", font=font(22 * scale), fill=TEXT, anchor="mm")
    d.text((w // 2, 200 * scale), "Dateien finden", font=font(12 * scale, False), fill=MUTED, anchor="mm")
    d.text((w // 2, 217 * scale), "Find any file", font=font(12 * scale, False), fill=MUTED, anchor="mm")
    d.rectangle([0, h - 6 * scale, w, h], fill=ACCENT)
    return img


def small(scale):
    w, h = 55 * scale, 58 * scale
    img = Image.new("RGB", (w, h), BG_BOT)
    mark(img, 9 * scale, 9 * scale, 37 * scale)
    return img


STEPS = {
    "de": ["1  Rechtsklick auf Ordner oder Laufwerk", "2  Namen eintippen: Text, *.hex oder Regex", "3  Text in den Dateien suchen", "4  Nach Dateityp filtern und öffnen"],
    "en": ["1  Right-click a folder or drive", "2  Type a name: text, *.hex or regex", "3  Search the text inside files", "4  Filter by file type and open"],
}
MENU = {"de": ["Öffnen", "Mit FindCraft durchsuchen", "Eigenschaften"], "en": ["Open", "Search with FindCraft", "Properties"]}
LABEL = {"de": ("Name", "Text"), "en": ("Filename", "Text")}
FILES = [("firmware-1.0.hex", "hex"), ("main.c", "c"), ("boot.hex", "hex"), ("uart.c", "c"), ("notes.txt", "txt")]


def frame(lang, step, k):
    """One picture of the animated installer page; k = 0..9 inside a step."""
    w, h = 960, 500
    img = Image.new("RGB", (w, h), (24, 26, 32))
    d = ImageDraw.Draw(img)
    d.text((40, 34), STEPS[lang][step], font=font(30), fill=TEXT)
    for i in range(4):
        d.rounded_rectangle([40 + i * 70, 84, 100 + i * 70, 90], radius=3, fill=ACCENT if i <= step else (60, 65, 75))
    f, fb = font(22, False), font(22)
    if step == 0:
        d.rounded_rectangle([90, 170, 250, 280], radius=12, fill=AMBER)
        d.rounded_rectangle([90, 150, 160, 190], radius=10, fill=AMBER)
        d.text((170, 310), "projects", font=f, fill=TEXT, anchor="mm")
        if k >= 3:
            d.rounded_rectangle([300, 170, 720, 350], radius=12, fill=(45, 49, 58))
            for i, s in enumerate(MENU[lang]):
                if i == 1 and k >= 6:
                    d.rounded_rectangle([310, 232, 710, 286], radius=8, fill=ACCENT)
                d.text((335, 200 + i * 59), s, font=fb if i == 1 else f, fill=BG_BOT if i == 1 and k >= 6 else TEXT, anchor="lm")
        x, y = 200 + min(k, 6) * 45, 240 + min(k, 6) * 4
        d.polygon([(x, y), (x, y + 32), (x + 9, y + 24), (x + 23, y + 23)], fill=TEXT, outline=BG_BOT)
        return img
    typed = ["*.hex;*.c", "TODO"]
    vals = [typed[0][: k + 1] if step == 1 else typed[0], "" if step == 1 else typed[1][: (k + 1) // 2] if step == 2 else typed[1]]
    for i in range(2):
        y = 115 + (1 - i) * 55  # content comes first, as in the window
        d.text((40, y + 22), LABEL[lang][i], font=f, fill=MUTED, anchor="lm")
        d.rounded_rectangle([140, y, 920, y + 44], radius=9, fill=BG_BOT, outline=ACCENT if step == i + 1 else (60, 65, 75), width=2)
        d.text((158, y + 22), vals[i], font=font(24), fill=TEXT, anchor="lm")
    rows = [x for x in FILES if x[1] != "txt"]
    if step == 1 and k < 5:
        rows = FILES
    if step >= 2 and (step > 2 or k >= 7):
        rows = [x for x in rows if x[0] != "boot.hex"]
    counts = {}
    for _, t in rows:
        counts[t] = counts.get(t, 0) + 1
    only = "c" if step == 3 and k >= 4 else None
    for i, (t, n) in enumerate(sorted(counts.items(), key=lambda x: (-x[1], x[0]))):
        y = 245 + i * 46
        if t == only:
            d.rounded_rectangle([40, y, 240, y + 38], radius=8, fill=(26, 96, 86))
        d.text((55, y + 19), "." + t, font=fb, fill=TEXT, anchor="lm")
        d.text((225, y + 19), str(n), font=f, fill=MUTED, anchor="rm")
    for i, (n, t) in enumerate([x for x in rows if only in (None, x[1])]):
        y = 245 + i * 46
        if step == 3 and k >= 7 and i == 0:
            d.rounded_rectangle([265, y, 920, y + 38], radius=8, fill=(26, 96, 86))
        d.text((285, y + 19), n, font=f, fill=TEXT, anchor="lm")
        if step >= 2 and (step > 2 or k >= 7):
            d.text((560, y + 19), "42:  // ", font=f, fill=MUTED, anchor="lm")
            d.text((640, y + 19), "TODO", font=fb, fill=AMBER, anchor="lm")
    return img


if __name__ == "__main__":
    ico = icon(256)
    ico.save(P / "findcraft.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    ico.save(P / "findcraft.png")
    for sc, tag in ((1, "100"), (2, "200")):
        large(sc).save(P / f"wizard-large-{tag}.bmp")
        small(sc).save(P / f"wizard-small-{tag}.bmp")
    (P / "howto").mkdir(exist_ok=True)
    for lang in STEPS:
        for n in range(40):
            frame(lang, n // 10, n % 10).quantize(128).save(P / "howto" / f"{lang}-{n:03d}.bmp")
    print("done")
