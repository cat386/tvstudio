"""Снимки экрана TV Studio (`docs/screens/*.screen`) → SVG.

Снимки пишет тест `cargo test --test screenshots -- --ignored`: по строке
на ряд клеток, клетка — `атрибут:код символа` (шестнадцатеричные числа).
Атрибут — как в tvision-rs: младший байт — цвет BIOS (текст и фон по
4 бита); флаг бита 24 — текст задан номером xterm-256 в битах 8–15, флаг
бита 25 — фон задан номером xterm-256 в битах 16–23.

    python docs/tools/screens.py        # все снимки
"""

import glob
import html
import os
import sys

FG_256 = 1 << 24
BG_256 = 1 << 25

# Стандартная палитра VGA для 16 цветов BIOS.
BIOS = [
    "#000000", "#0000aa", "#00aa00", "#00aaaa", "#aa0000", "#aa00aa", "#aa5500", "#aaaaaa",
    "#555555", "#5555ff", "#55ff55", "#55ffff", "#ff5555", "#ff55ff", "#ffff55", "#ffffff",
]


def xterm(n):
    if n < 16:
        return BIOS[n]
    if n < 232:
        n -= 16
        steps = [0, 95, 135, 175, 215, 255]
        r, g, b = steps[n // 36], steps[(n // 6) % 6], steps[n % 6]
        return f"#{r:02x}{g:02x}{b:02x}"
    v = 8 + 10 * (n - 232)
    return f"#{v:02x}{v:02x}{v:02x}"


def colors(attr):
    fg = xterm((attr >> 8) & 0xFF) if attr & FG_256 else BIOS[attr & 0x0F]
    bg = xterm((attr >> 16) & 0xFF) if attr & BG_256 else BIOS[(attr >> 4) & 0x0F]
    return fg, bg


CW, CH = 9, 18  # размер клетки в единицах SVG
FONT = "Cascadia Mono, Consolas, 'DejaVu Sans Mono', monospace"


def to_svg(path):
    lines = open(path, encoding="utf-8").read().split("\n")
    w, h = map(int, lines[0].split())
    rows = []
    for line in lines[1:h + 1]:
        cells = []
        for c in line.split():
            a, ch = c.split(":")
            cells.append((int(a, 16), chr(int(ch, 16))))
        rows.append(cells)
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w * CW} {h * CH}" '
        f'width="{w * CW}" height="{h * CH}" font-family="{FONT}" font-size="15">'
    ]
    # Фон: подряд идущие клетки одного цвета — одним прямоугольником.
    for y, cells in enumerate(rows):
        x = 0
        while x < w:
            bg = colors(cells[x][0])[1]
            x2 = x
            while x2 < w and colors(cells[x2][0])[1] == bg:
                x2 += 1
            out.append(f'<rect x="{x * CW}" y="{y * CH}" width="{(x2 - x) * CW}" height="{CH}" fill="{bg}"/>')
            x = x2
    # Текст: подряд идущие символы одного цвета — одним <text> со своим x
    # у каждого символа, чтобы буквы стояли ровно по клеткам.
    for y, cells in enumerate(rows):
        x = 0
        while x < w:
            fg = colors(cells[x][0])[0]
            xs, chars = [], []
            x2 = x
            while x2 < w and colors(cells[x2][0])[0] == fg:
                ch = cells[x2][1]
                if ch not in (" ", "\0"):
                    xs.append(str(x2 * CW + (CW if ord(ch) > 0xFFFF else CW / 2)))
                    chars.append(ch)
                x2 += 1
            if chars:
                text = html.escape("".join(chars))
                out.append(
                    f'<text y="{y * CH + 14}" fill="{fg}" text-anchor="middle" xml:space="preserve" '
                    f'x="{" ".join(xs)}">{text}</text>'
                )
            x = x2
    out.append("</svg>")
    return "\n".join(out)


def main():
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "screens")
    names = sys.argv[1:]
    for p in sorted(glob.glob(os.path.join(here, "*.screen"))):
        name = os.path.splitext(os.path.basename(p))[0]
        if names and name not in names:
            continue
        with open(os.path.join(here, name + ".svg"), "w", encoding="utf-8", newline="\n") as f:
            f.write(to_svg(p))
        print(name + ".svg")


if __name__ == "__main__":
    main()
