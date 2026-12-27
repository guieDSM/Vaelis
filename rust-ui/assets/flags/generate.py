# SPDX-License-Identifier: GPL-3.0-only
from pathlib import Path
from math import cos, sin, tau
from PIL import Image, ImageDraw

CODES = "EU FR DE NL PL GB NG RU ES CH AL US JP SG TR FI SE CA IN NO IT XX".split()
RED, WHITE, BLUE, GREEN, GOLD = "#c8102e", "#ffffff", "#003580", "#008753", "#ffcc00"
atlas = Image.new("RGB", (264, 128))
for i, code in enumerate(CODES):
    tile = Image.new("RGB", (160, 112), WHITE)
    d = ImageDraw.Draw(tile)

    def rect(x, y, w, h, color):
        d.rectangle((round(x*4), round(y*4), round((x+w)*4)-1, round((y+h)*4)-1), fill=color)

    def poly(points, color):
        d.polygon([(round(x*4), round(y*4)) for x, y in points], fill=color)

    def disk(x, y, r, color):
        d.ellipse(tuple(round(v*4) for v in (x-r, y-r, x+r, y+r)), fill=color)

    def star(x, y, r, color):
        poly([(x+cos(tau*(j/10-.25))*r*(1 if j%2==0 else .42),
               y+sin(tau*(j/10-.25))*r*(1 if j%2==0 else .42)) for j in range(10)], color)

    stripes = {
        "FR": (BLUE, WHITE, RED), "NG": (GREEN, WHITE, GREEN), "IT": (GREEN, WHITE, RED),
        "DE": ("#151515", "#dd0000", GOLD), "NL": (RED, WHITE, "#21468b"),
        "PL": (WHITE, RED), "RU": (WHITE, "#1851a3", RED), "ES": (RED, GOLD, GOLD, RED),
        "SG": (RED, WHITE), "IN": ("#ff9933", WHITE, "#138808"),
        "US": tuple(WHITE if j%2 else RED for j in range(13)),
    }
    if code in stripes:
        colors = stripes[code]
        for j, color in enumerate(colors):
            if code in ("FR", "NG", "IT"):
                rect(j*40/3, 0, 40/3, 28, color)
            else:
                rect(0, j*28/len(colors), 40, 28/len(colors), color)

    if code == "EU":
        rect(0, 0, 40, 28, BLUE)
        for j in range(12):
            star(20+8*cos(tau*j/12), 14+8*sin(tau*j/12), 1.65, GOLD)
    elif code == "GB":
        rect(0, 0, 40, 28, BLUE)
        for points in [[(0,0),(4,0),(40,24),(40,28),(36,28),(0,4)],
                       [(36,0),(40,0),(40,4),(4,28),(0,28),(0,24)]]:
            poly(points, WHITE)
        poly([(0,0),(2,0),(40,26),(40,28)], RED)
        poly([(40,0),(40,2),(0,28),(0,26)], RED)
        rect(0, 9.5, 40, 9, WHITE)
        rect(15.5, 0, 9, 28, WHITE)
        rect(0, 11.5, 40, 5, RED)
        rect(17.5, 0, 5, 28, RED)
    elif code == "ES":
        rect(10, 11, 5, 6, RED)
        rect(11, 12, 3, 3, GOLD)
        rect(9, 10, 7, 1, RED)
    elif code == "CH":
        rect(0, 0, 40, 28, RED)
        rect(11, 11, 18, 6, WHITE)
        rect(17, 5, 6, 18, WHITE)
    elif code == "AL":
        rect(0, 0, 40, 28, "#e41e20")
        wing = [(20,17),(16,15),(10,9),(10,14),(12,17),(10,17),(14,20),(17,20),
                (15,23),(18,22),(20,24),(21,16),(18,8),(14,7),(15,10),(17,10),(18,15)]
        poly(wing, "#151515")
        poly([(40-x,y) for x,y in wing], "#151515")
    elif code == "US":
        rect(0, 0, 17, 28*7/13, BLUE)
        for row in range(9):
            count = 6-row%2
            for col in range(count):
                disk((col+1+row%2*.5)*17/7, (row+1)*1.5, .47, WHITE)
    elif code == "JP":
        disk(20, 14, 8, RED)
    elif code in ("SG", "TR"):
        if code == "TR":
            rect(0, 0, 40, 28, RED)
            disk(15, 14, 8, WHITE)
            disk(17, 14, 6.3, RED)
            star(24, 14, 4.1, WHITE)
        else:
            disk(8, 7, 5.2, WHITE)
            disk(10, 7, 4.5, RED)
            for j in range(5):
                star(13+3.1*cos(tau*(j/5-.25)), 7+3.1*sin(tau*(j/5-.25)), 1.08, WHITE)
    elif code in ("FI", "SE", "NO"):
        bg, cross = {"FI": (WHITE, BLUE), "SE": ("#006aa7", GOLD), "NO": (RED, WHITE)}[code]
        rect(0, 0, 40, 28, bg)
        rect(0, 10, 40, 8, cross)
        rect(11, 0, 8, 28, cross)
        if code == "NO":
            rect(0, 12, 40, 4, BLUE)
            rect(13, 0, 4, 28, BLUE)
    elif code == "CA":
        rect(0, 0, 9, 28, RED)
        rect(31, 0, 9, 28, RED)
        leaf = [(20,4),(22,9),(24,8),(23,14),(27,11),(27,14),(30,14),(27,19),
                (24,20),(25,22),(21,21),(21,25),(19,25),(19,21),(15,22),(16,20),
                (13,19),(10,14),(13,14),(13,11),(17,14),(16,8),(18,9)]
        poly(leaf, RED)
    elif code == "IN":
        disk(20, 14, 4.15, BLUE)
        disk(20, 14, 3.25, WHITE)
        for j in range(24):
            a = tau*j/24
            d.line((80, 56, 80+13*cos(a), 56+13*sin(a)), fill=BLUE)
    elif code == "XX":
        rect(0, 0, 40, 28, "#606a75")
        d.ellipse((48, 24, 112, 88), outline=WHITE, width=5)
        d.ellipse((66, 24, 94, 88), outline=WHITE, width=4)
        rect(12, 13.5, 16, 1, WHITE)

    tile = tile.resize((40, 28), Image.Resampling.LANCZOS)
    # Extrude two pixels on every edge, including the corners.
    for y in range(32):
        for x in range(44):
            atlas.putpixel((i%6*44+x, i//6*32+y),
                           tile.getpixel((min(39, max(0, x-2)), min(27, max(0, y-2)))))
atlas.save(Path(__file__).with_name("atlas.png"), optimize=True)
