#!/usr/bin/env python3
"""Draws Panthalassa's own logo for every System, as SVGs in whole pixels: the System's shape with the
fin where its maker's logo would be, and its short name in the app's lettering.
None is traced from an official logo. The Systems and their colours come from src/systems.rs, the fin
from src/wordmark.rs. A tile is 72 pixels wide, so it stays sharp at 216 and 360.
Usage: logos.py <out folder>"""
import pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parents[3]
N = 72
W, G, D, K, INK = '#ffffff', '#c3cee0', '#7d8ba6', '#2c3854', '#0b2350'
DARK, EDGE = '#55648a', '#a3b2d0'  # the black consoles, light enough for their dark tiles
RED, YELLOW, GREEN, SKY = '#ee2b33', '#ffe04a', '#b9e84a', '#8fdcff'

LETTERS = {
    'B': 'xxxx. xx.xx xxxx. xx.xx xx.xx xxxxx xxxx.', 'C': '.xxxx xxxxx xx... xx... xx... xxxxx .xxxx',
    'D': 'xxxx. xxxxx xx.xx xx.xx xx.xx xxxxx xxxx.', 'E': 'xxxxx xxxxx xx... xxxx. xx... xxxxx xxxxx',
    'G': '.xxxx xxxxx xx... xx.xx xx.xx xxxxx .xxxx', 'H': 'xx.xx xx.xx xxxxx xxxxx xx.xx xx.xx xx.xx',
    'I': 'xx xx xx xx xx xx xx', 'M': 'xx...xx xxx.xxx xxxxxxx xxxxxxx xx.x.xx xx...xx xx...xx',
    'N': 'xx..xx xxx.xx xxxxxx xxxxxx xx.xxx xx..xx xx..xx', 'P': 'xxxx. xxxxx xx.xx xxxxx xxxx. xx... xx...',
    'S': '.xxxx xxxxx xx... xxxxx ...xx xxxxx xxxx.', 'T': 'xxxxxx xxxxxx ..xx.. ..xx.. ..xx.. ..xx.. ..xx..',
    'U': 'xx.xx xx.xx xx.xx xx.xx xx.xx xxxxx .xxx.', 'W': 'xx...xx xx...xx xx.x.xx xxxxxxx xxxxxxx xxx.xxx xx...xx',
    '1': '.xx xxx .xx .xx .xx .xx .xx', '2': 'xxxx. xxxxx ...xx .xxx. xx... xxxxx xxxxx',
    '3': 'xxxx. xxxxx ...xx .xxx. ...xx xxxxx xxxx.', '4': 'xx.xx xx.xx xx.xx xxxxx xxxxx ...xx ...xx',
    '5': 'xxxxx xxxxx xx... xxxx. ...xx xxxxx xxxx.', '6': '.xxxx xxxxx xx... xxxx. xx.xx xxxxx .xxx.',
}
FIN = [(float(x), float(y)) for x, y in re.findall(r'\(([\d.]+), ([\d.]+)\)', re.search(
    r'pub const FIN[^=]*= \[(.*?)\];', (ROOT / 'src/wordmark.rs').read_text(), re.S)[1])]


def inside(points, x, y):
    crossed = False
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        if (ay > y) != (by > y) and x < ax + (y - ay) / (by - ay) * (bx - ax):
            crossed = not crossed
    return crossed


class Art:
    def __init__(self):
        self.at = {}

    def poly(self, colour, *points):
        for y in range(N):
            for x in range(N):
                if inside(list(points), x + .5, y + .5):
                    self.at[x, y] = colour

    def box(self, colour, x, y, w, h, r=0, corners='1234'):
        """`r` cuts the corners round: 1 top left, 2 top right, 3 bottom right, 4 bottom left."""
        for j in range(h):
            for i in range(w):
                for name, cx, cy in ('1', r, r), ('2', w - r, r), ('3', w - r, h - r), ('4', r, h - r):
                    dx = (cx - i - .5) * (1 if name in '14' else -1)
                    dy = (cy - j - .5) * (1 if name in '12' else -1)
                    if name in corners and dx > 0 and dy > 0 and dx * dx + dy * dy > r * r:
                        break
                else:
                    self.at[x + i, y + j] = colour

    def disc(self, colour, cx, cy, rx, ry=None):
        ry = ry or rx
        for y in range(N):
            for x in range(N):
                if ((x + .5 - cx) / rx) ** 2 + ((y + .5 - cy) / ry) ** 2 <= 1:
                    self.at[x, y] = colour

    def button(self, colour, x, y, middle=None):
        self.box(colour, x, y, 6, 6, 2)
        if middle: self.box(middle, x + 2, y + 2, 2, 2)

    def fin(self, x, y, h, colour=RED):
        """The fin, `h` high, with its upper left corner at (x, y)."""
        s = h / 7
        self.poly(colour, *[(x + a * s, y + h - b * s) for a, b in FIN])

    def cross(self, colour, x, y, arm=2, thick=2):
        self.box(colour, x + arm, y, thick, 2 * arm + thick)
        self.box(colour, x, y + arm, 2 * arm + thick, thick)

    def diamond(self, colour, x, y, gap=2, size=2):
        for dx, dy in (gap, 0), (0, gap), (2 * gap, gap), (gap, 2 * gap):
            self.box(colour, x + dx, y + dy, size, size)

    def lined(self):
        """With an ink line round everything."""
        line = {(x + i, y + j): INK for x, y in self.at for i in (-1, 0, 1) for j in (-1, 0, 1)}
        self.at = line | self.at


def nes(a, c):
    a.box(G, 12, 20, 48, 11, 2, '12')
    a.box(W, 12, 20, 48, 3, 2, '12')
    a.box(D, 14, 31, 44, 10, 1, '34')
    a.box(INK, 12, 30, 48, 1)
    a.box(K, 14, 33, 44, 3)
    a.box(INK, 38, 23, 1, 7)
    a.fin(20, 23, 7)
    a.box(c, 18, 38, 5, 2); a.box(c, 25, 38, 5, 2)
    a.box(INK, 42, 37, 4, 3); a.box(INK, 49, 37, 4, 3)
    for x in range(42, 58, 3):
        a.box(D, x, 24, 1, 5)


def gb(a, c):
    a.box(G, 24, 7, 25, 38, 2); a.box(G, 40, 36, 9, 9, 9, '3')
    for x, y in [(x, y) for x in range(40, 49) for y in range(36, 45)]:
        if (x - 40) ** 2 + (y - 36) ** 2 > 81: a.at.pop((x, y), None)
    a.box(W, 24, 7, 25, 2, 2, '12')
    a.box(D, 27, 11, 19, 15, 2); a.box(GREEN, 30, 13, 13, 11)
    a.fin(33, 14, 8, INK)
    a.cross(INK, 27, 30)
    a.box(c, 42, 29, 3, 3); a.box(c, 38, 32, 3, 3)
    for i in range(3):
        for j in range(4): a.box(D, 38 + 3 * i + (j < 2), 38 + j, 1, 1)


def snes(a, c):
    a.box(D, 23, 9, 26, 15, 2, '12'); a.box(K, 26, 12, 20, 10)
    a.box(W, 27, 13, 18, 9); a.fin(32, 14, 7)
    a.box(G, 11, 26, 50, 15, 3); a.box(W, 11, 26, 50, 3, 3, '12')
    a.box(G, 18, 22, 36, 9, 2, '12'); a.box(W, 18, 22, 36, 2, 2, '12')
    a.box(K, 22, 24, 28, 2)
    a.box(c, 20, 29, 7, 5); a.box(c, 45, 29, 7, 5); a.box(D, 31, 29, 10, 3)
    a.box(INK, 11, 36, 50, 1)
    a.box(K, 18, 38, 10, 2); a.box(K, 32, 38, 10, 2); a.box(RED, 55, 38, 2, 2)


def n64(a, c):
    a.box(G, 11, 12, 50, 17, 8)
    a.box(G, 11, 18, 11, 25, 5, '34'); a.box(G, 50, 18, 11, 25, 5, '34'); a.box(G, 30, 18, 12, 27, 5, '34')
    a.box(W, 19, 12, 34, 2)
    a.cross(K, 15, 17)
    a.fin(33, 14, 7)
    a.disc(K, 36, 30, 5); a.disc(W, 36, 30, 3)
    for x, y in (51, 15), (48, 18), (54, 18), (51, 21): a.box(YELLOW, x, y, 3, 3)
    a.box(c, 45, 23, 3, 3); a.box(SKY, 42, 19, 3, 3)


def gbc(a, c):
    a.box(c, 24, 7, 24, 38, 5); a.box(YELLOW, 26, 8, 20, 1); a.box(YELLOW, 25, 10, 1, 28)
    a.box(K, 26, 11, 20, 18, 6, '34')
    for i, s in enumerate([RED, '#ff9a3d', YELLOW, '#5fd06a', '#4aa8ff', '#9a6bff']):
        a.box(s, 30 + 2 * i, 13, 2, 11)
    a.fin(32, 14, 9, W)
    a.cross(INK, 27, 32)
    a.box(INK, 42, 31, 3, 3); a.box(INK, 38, 34, 3, 3)
    for i in range(3): a.box(INK, 38 + 2 * i, 40, 1, 2)


def gba(a, c):
    a.box(G, 10, 15, 52, 24, 8); a.box(G, 17, 13, 38, 6, 2, '12')
    a.box(D, 13, 13, 9, 4, 2, '1'); a.box(D, 50, 13, 9, 4, 2, '2')
    a.box(W, 22, 13, 28, 2)
    a.box(K, 22, 17, 28, 19, 2); a.box(SKY, 25, 19, 22, 14); a.box(c, 25, 30, 22, 3)
    a.fin(31, 21, 10)
    a.cross(INK, 13, 22)
    a.box(INK, 56, 22, 3, 3); a.box(INK, 52, 25, 3, 3)
    a.box(D, 15, 31, 3, 1); a.box(D, 15, 33, 3, 1)


def gc(a, c):
    a.box(D, 24, 7, 24, 9, 3, '12'); a.box(None, 27, 10, 18, 6)
    a.at = {p: v for p, v in a.at.items() if v}
    a.poly(W, (20, 13), (52, 13), (57, 23), (15, 23))
    a.box(G, 15, 23, 42, 20, 1, '34')
    a.disc(D, 36, 18, 12, 4.4); a.disc(K, 36, 17.5, 10, 3.4)
    a.box(INK, 15, 23, 42, 1)
    a.fin(32, 25, 8)
    a.box(K, 18, 35, 36, 6, 1)
    for x in 20, 29, 38, 47: a.box(c, x, 36, 5, 4, 1); a.box(W, x + 2, 37, 1, 2)


def clam(a, body, top, wide):
    x = 36 - wide // 2
    a.box(body, x, 7, wide, 18, 3, '12'); a.box(body, x, 27, wide, 18, 3, '34')
    a.box(D, x + 4, 25, wide - 8, 2)
    a.box(W, x + 2, 7, wide - 4, 1)
    a.box(K, 36 - top // 2, 9, top, 14)


def nds(a, c):
    clam(a, G, 20, 40)
    a.box(SKY, 27, 10, 18, 12); a.fin(31, 11, 9)
    for y in 12, 15, 18: a.box(D, 20, y, 3, 1); a.box(D, 49, y, 3, 1)
    a.box(K, 26, 29, 20, 14); a.box(W, 27, 30, 18, 12)
    a.box(c, 29, 33, 9, 1); a.box(c, 29, 36, 6, 1); a.poly(RED, (36, 40), (41, 33), (43, 34), (38, 41))
    a.cross(INK, 18, 32, 2, 2); a.diamond(INK, 48, 32)


def n3ds(a, c):
    clam(a, c, 34, 42)
    a.box(INK, 20, 10, 32, 12)
    a.fin(28, 11, 10, SKY); a.fin(32, 11, 10, RED)
    a.fin(30, 11, 10, W)
    a.box(K, 27, 29, 18, 13); a.box(SKY, 28, 30, 16, 11)
    a.box(W, 30, 32, 5, 3); a.box(W, 37, 32, 5, 3); a.box(W, 30, 37, 5, 3); a.box(W, 37, 37, 5, 3)
    a.button(W, 18, 28); a.cross(INK, 18, 36, 2, 2); a.diamond(W, 48, 31)


def wii(a, c):
    a.poly(D, (17, 45), (22, 38), (39, 38), (44, 45))
    a.box(W, 23, 7, 16, 34, 1); a.box(G, 36, 8, 3, 33)
    a.box(c, 28, 10, 3, 19)
    a.fin(27, 31, 7)
    a.box(W, 47, 13, 9, 32, 2); a.box(G, 54, 15, 2, 28)
    a.cross(K, 49, 16, 1, 2); a.box(c, 50, 24, 3, 3)
    a.box(K, 49, 30, 1, 1); a.box(K, 51, 30, 1, 1); a.box(K, 53, 30, 1, 1)
    a.box(D, 50, 35, 3, 1); a.box(D, 50, 37, 3, 1)


def wiiu(a, c):
    a.box(K, 9, 12, 54, 29, 6); a.box(D, 15, 12, 42, 1)
    a.box(INK, 19, 15, 34, 21); a.box(c, 20, 16, 32, 19)
    a.box(SKY, 20, 29, 32, 6)
    for x in range(20, 52, 8): a.box(SKY, x, 28, 4, 1); a.box(W, x, 29, 4, 1)
    a.fin(30, 17, 11)
    a.button(W, 12, 16, D); a.button(W, 54, 16, D)
    a.cross(W, 12, 26, 2, 2); a.diamond(W, 54, 26)
    a.box(W, 35, 38, 2, 1)


def switch(a, c):
    a.box(K, 21, 12, 30, 29); a.box(SKY, 23, 14, 26, 25)
    a.fin(28, 18, 16)
    a.box(W, 8, 12, 11, 29, 5, '14'); a.box(c, 53, 12, 11, 29, 5, '23')
    a.button(K, 10, 16); a.diamond(K, 10, 27)
    a.button(W, 55, 30); a.diamond(W, 55, 17)


def switch2(a, c):
    a.box(K, 7, 11, 58, 29, 5); a.box(INK, 17, 11, 1, 29); a.box(INK, 54, 11, 1, 29)
    a.box(c, 15, 11, 2, 29); a.box(c, 55, 11, 2, 29)
    a.box(SKY, 20, 14, 32, 23)
    a.fin(26, 18, 14); a.fin(38, 24, 8)
    a.button(c, 8, 15, W); a.diamond(W, 8, 26)
    a.button(c, 58, 28, W); a.diamond(W, 58, 15)
    a.poly(D, (24, 41), (48, 41), (52, 44), (20, 44))


def ps1(a, c):
    a.box(G, 13, 9, 46, 30, 2); a.box(W, 13, 9, 46, 2, 2, '12')
    a.disc(D, 36, 23, 13.4); a.disc(G, 36, 23, 12.4); a.disc(W, 36, 23, 9)
    a.fin(31, 17, 11)
    a.button(D, 16, 31, W); a.button(D, 50, 31, W)
    a.box(D, 13, 39, 46, 5, 1, '34'); a.box(K, 18, 40, 15, 2); a.box(K, 39, 40, 15, 2)


def ps2(a, c):
    a.box(EDGE, 18, 41, 36, 4, 1)
    a.box(DARK, 23, 6, 13, 35, 1); a.box(DARK, 36, 9, 13, 32, 1)
    a.box('#4aa8ff', 23, 6, 2, 35); a.box(INK, 36, 9, 1, 32)
    for x in 39, 42, 45: a.box(INK, x, 11, 1, 28)
    a.box(INK, 27, 9, 6, 17); a.box(D, 29, 10, 1, 15)
    a.fin(27, 29, 7); a.box(SKY, 28, 38, 2, 1); a.box(GREEN, 31, 38, 2, 1)


def psp(a, c):
    a.box(DARK, 6, 14, 60, 25, 11); a.box(EDGE, 16, 14, 40, 1)
    a.box(INK, 17, 16, 38, 21); a.box(SKY, 18, 17, 36, 19)
    a.poly('#4aa8ff', (18, 30), (54, 24), (54, 36), (18, 36))
    a.fin(29, 19, 14)
    a.cross(W, 9, 21, 2, 2); a.box(EDGE, 10, 30, 4, 4, 1); a.diamond(W, 57, 21)


def ps3(a, c):
    a.disc(DARK, 36, 38, 29, 21)
    a.at = {(x, y): v for (x, y), v in a.at.items() if y < 33}
    a.box(DARK, 8, 31, 56, 8, 2, '34'); a.box(EDGE, 8, 31, 56, 1)
    for x in range(N):
        tops = [y for y in range(31) if (x, y) in a.at]
        if tops: a.at[x, tops[0]] = EDGE
    a.box(INK, 28, 34, 26, 1); a.box(SKY, 12, 35, 3, 2); a.box(RED, 57, 35, 3, 2)
    a.fin(31, 20, 10)
    a.box(EDGE, 13, 39, 6, 2); a.box(EDGE, 53, 39, 6, 2)


def ps4(a, c):
    a.poly(DARK, (18, 13), (64, 13), (56, 27), (8, 27)); a.poly(EDGE, (18, 13), (34, 13), (26, 27), (8, 27))
    a.poly('#4aa8ff', (34, 13), (36, 13), (28, 27), (26, 27))
    a.fin(38, 15, 10)
    a.poly(DARK, (8, 28), (56, 28), (59, 33), (11, 33)); a.poly(DARK, (11, 34), (59, 34), (56, 40), (8, 40))
    a.poly(K, (57, 27), (64, 14), (64, 28), (60, 33))
    a.poly(K, (60, 34), (64, 29), (64, 31), (57, 40))
    a.box(INK, 30, 30, 18, 1); a.box(W, 15, 36, 5, 1); a.box(W, 23, 36, 5, 1)


def ps5(a, c):
    a.disc(D, 36, 43, 12, 2.4)
    a.box(K, 29, 9, 14, 33, 2)
    a.poly(W, (21, 6), (26, 5), (31, 12), (32, 28), (30, 42), (24, 42), (23, 24))
    a.poly(W, (51, 6), (46, 5), (41, 12), (40, 28), (42, 42), (48, 42), (49, 24))
    a.poly(G, (51, 6), (49, 6), (46, 24), (46, 42), (48, 42), (49, 24))
    a.poly(c, (31, 12), (32, 12), (33, 28), (31, 42), (30, 42), (32, 28))
    a.poly(c, (41, 12), (40, 12), (39, 28), (41, 42), (42, 42), (40, 28))
    a.fin(33, 17, 7)


MARKS = {'3ds': n3ds} | {f.__name__: f for f in (
    nes, gb, snes, n64, gbc, gba, gc, nds, wii, wiiu, switch, switch2, ps1, ps2, psp, ps3, ps4, ps5)}


def tall(letter):
    """Its rows with three more, where it has only stems, so that its bars stay thin."""
    ink = [row.count('x') for row in letter]
    stems = [r for r in range(1, 6) if ink[r] == min(ink[1:6])]
    return [letter[r] for r in sorted([*range(7), *(stems * 3)[:3]])]


def lettering(name):
    """The name under the mark: twice as large if it fits, or slim and tall."""
    width = lambda ch, s: 2 * s if ch == ' ' else round(6.4 * s) if ch == 'A' else len(LETTERS[ch].split()[0]) * s
    s = 2 if sum(width(ch, 2) + 2 for ch in name) - 2 <= 62 else 1
    high = 14 if s == 2 else 10
    gap = s if s == 2 else 1
    x = (N - sum(width(ch, s) + gap for ch in name) + gap) // 2
    y = 50 + (14 - high) // 2
    art = Art()
    for ch in name:
        if ch == 'A':
            sx, sy = s, high / 7
            art.poly(RED, *[(x + a * sx, y + high - b * sy) for a, b in FIN])
            for j in range(high if s == 2 else 0):  # light on its back, like the shark's
                art.at[min(i for i, k in art.at if k == y + j and i >= x), y + j] = '#ffb3a8'
        elif ch != ' ':
            shape = LETTERS[ch].split()
            for j, row in enumerate([row for row in shape for _ in range(2)] if s == 2 else tall(shape)):
                for i, on in enumerate(row):
                    if on == 'x': art.box(W, x + i * s, y + j, s, 1)
        x += width(ch, s) + gap
    art.lined()
    return art.at | {(x, y + 1): INK for x, y in art.at if (x, y + 1) not in art.at}


def paths(at):
    rows = {}
    for x, y in sorted(at, key=lambda p: (p[1], p[0])):
        runs = rows.setdefault(at[x, y], [])
        if runs and runs[-1][1] == y and runs[-1][0] + runs[-1][2] == x: runs[-1][2] += 1
        else: runs.append([x, y, 1])
    return ''.join(f'<path fill="{colour}" d="' + ''.join(f'M{x} {y}h{w}v1h-{w}z' for x, y, w in runs) + '"/>'
                   for colour, runs in rows.items())


def logo(id, short, colour):
    art = Art()
    MARKS[id](art, colour)
    down = max(0, 42 - max(y for _, y in art.at))  # the low ones stand nearer to the name
    art.at = {(x, y + down): v for (x, y), v in art.at.items()}
    art.lined()
    return paths(art.at | lettering(short))


def systems():
    source = (ROOT / 'src/systems.rs').read_text().split('pub static SYSTEMS')[1]
    return [(i, s, '#' + c.lower()) for i, s, c in re.findall(
        r'\bid: "(\w+)",.*?short: "([^"]+)",.*?colour: 0x(\w{6})', source, re.S)][:len(MARKS)]


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for id, short, colour in systems():
        (out / f'{id}.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {N} {N}" '
                                       f'shape-rendering="crispEdges">{logo(id, short, colour)}</svg>\n')
