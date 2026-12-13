#!/usr/bin/env python3
"""Writes made-up EPUBs to test large libraries with.

    tools/make-library.py <folder> [count]

Every book has a cover, an author and two short chapters. Some are in a
series, some have no cover, and a few are damaged on purpose.
"""
import io
import random
import sys
import zipfile
from pathlib import Path

from PIL import Image, ImageDraw

FIRST = "Ada Ben Clara Daniel Edith Felix Grace Hugo Iris Jonas Kira Leo Maya Nils Olga Paul Rosa Sami Tessa Yusuf".split()
LAST = "Abbott Berg Castro Dunn Ellis Falk Grant Holm Ibsen Jansen Khan Lund Moreau Novak Okafor Petit Quinn Rossi Silva Wolf".split()
ADJECTIVE = "Quiet Broken Golden Last Hidden Distant Burning Silver Empty Northern Paper Salt Winter Early Long".split()
NOUN = "River Garden Letter House Island Season Mirror Road Harbour Forest Clock Bridge Summer Orchard Language".split()

CONTAINER = """<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles>
<rootfile full-path="OEBPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"""


def cover(rng, title):
    hue = rng.randrange(360)
    image = Image.new("RGB", (600, 900), f"hsl({hue}, 35%, 30%)")
    draw = ImageDraw.Draw(image)
    for _ in range(14):
        x, y, r = rng.randrange(600), rng.randrange(900), rng.randrange(40, 220)
        draw.ellipse((x - r, y - r, x + r, y + r), outline=f"hsl({(hue + 40) % 360}, 45%, {rng.randrange(40, 75)}%)", width=8)
    draw.text((50, 70), title.replace(" ", "\n"), fill="#fff4e0", font_size=72)
    out = io.BytesIO()
    image.save(out, "JPEG", quality=70)
    return out.getvalue()


def book(rng, number):
    title = f"The {rng.choice(ADJECTIVE)} {rng.choice(NOUN)} {number}"
    first, last = rng.choice(FIRST), rng.choice(LAST)
    series = f'<meta name="calibre:series" content="{last} Cycle"/><meta name="calibre:series_index" content="{rng.randrange(1, 8)}"/>'
    has_cover = number % 10 != 0
    opf = f"""<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf"><dc:identifier id="id">made-up-{number}</dc:identifier>
<dc:title>{title}</dc:title><dc:creator opf:file-as="{last}, {first}">{first} {last}</dc:creator><dc:language>en</dc:language>
{series if number % 3 == 0 else ""}<meta name="cover" content="cover"/></metadata><manifest>
{'<item id="cover" href="cover.jpg" media-type="image/jpeg"/>' if has_cover else ""}
<item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
</manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>"""
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as file:
        file.writestr("mimetype", "application/epub+zip", zipfile.ZIP_STORED)
        file.writestr("META-INF/container.xml", CONTAINER)
        file.writestr("OEBPS/book.opf", opf)
        for name in "ab":
            text = "".join(f"<p>{' '.join(rng.choice(NOUN).lower() for _ in range(60))}.</p>" for _ in range(20))
            file.writestr(f"OEBPS/{name}.xhtml", f'<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Part {name}</h1>{text}</body></html>')
        if has_cover:
            file.writestr("OEBPS/cover.jpg", cover(rng, title), zipfile.ZIP_STORED)
    return out.getvalue()


def main():
    folder = Path(sys.argv[1])
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 3000
    for number in range(1, count + 1):
        rng = random.Random(number)
        place = folder / f"shelf {number % 40:02}"
        place.mkdir(parents=True, exist_ok=True)
        data = book(rng, number)
        if number % 500 == 0:
            data = data[: len(data) // 2]
        (place / f"made_up_book_{number}.epub").write_bytes(data)


main()
