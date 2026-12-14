#!/usr/bin/env python3
"""Writes a small set of difficult books for trying Recto by hand.

    tools/make-demo-books.py <folder>

Each one strains something different; its title says what.
"""
import base64
import io
import random
import shutil
import struct
import subprocess
import sys
import zipfile
import zlib
from pathlib import Path

from PIL import Image, ImageDraw

WORDS = ("river garden letter house island season mirror road harbour forest clock bridge summer orchard language under "
         "over the a of and to in was had with that from slowly quietly never always again before after").split()
CONTAINER = """<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles>
<rootfile full-path="OEBPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"""
rng = random.Random(7)


def sentence():
    return (" ".join(rng.choice(WORDS) for _ in range(rng.randrange(6, 22))) + ".").capitalize()


def paragraph():
    return " ".join(sentence() for _ in range(rng.randrange(2, 7)))


def picture(width, height, label, quality=88):
    """Noise on top of shapes, so it compresses as badly as a photograph."""
    image = Image.effect_noise((width // 4, height // 4), 60).resize((width, height)).convert("RGB")
    tint = Image.new("RGB", image.size, f"hsl({rng.randrange(360)}, 50%, 45%)")
    image = Image.blend(image, tint, 0.6)
    draw = ImageDraw.Draw(image)
    for i in range(0, max(width, height) * 2, max(width, height) // 60):
        draw.line((i, 0, 0, i), fill="#fff4e0", width=2)
    draw.text((width // 12, height // 12), label, fill="#1a1613", font_size=max(width // 14, 12))
    out = io.BytesIO()
    image.save(out, "JPEG", quality=quality)
    return out.getvalue()


def epub(title, chapters, author="Recto Demo", language="en", files=None, cover=True, css="", extra=None, nested=False):
    """chapters: (title, body html). files: name to bytes, kept next to them."""
    files = dict(files or {})
    if cover:
        files["cover.jpg"] = picture(600, 900, title[:14], 75)
    items, spine, entries = [], [], []
    for i, (name, _) in enumerate(chapters):
        items.append(f'<item id="c{i}" href="c{i}.xhtml" media-type="application/xhtml+xml"/>')
        spine.append(f'<itemref idref="c{i}"/>')
        entries.append((name, f"c{i}.xhtml"))
    for i, name in enumerate(files):
        properties = ' properties="cover-image"' if name == "cover.jpg" else ""
        items.append(f'<item id="f{i}" href="{name}" media-type="image/jpeg"{properties}/>')
    if nested:
        parts = [entries[i:i + 25] for i in range(0, len(entries), 25)]
        links = "".join(
            f'<li><a href="{part[0][1]}">Part {n + 1}</a><ol>' + "".join(f'<li><a href="{h}">{t}</a></li>' for t, h in part) + "</ol></li>"
            for n, part in enumerate(parts))
    else:
        links = "".join(f'<li><a href="{h}">{t}</a></li>' for t, h in entries)
    creator = f"<dc:creator>{author}</dc:creator>" if author else ""
    opf = f"""<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">recto-demo-{title}</dc:identifier><dc:title>{title}</dc:title>
{creator}<dc:language>{language}</dc:language></metadata><manifest>{''.join(items)}
<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/></manifest><spine>{''.join(spine)}</spine></package>"""
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as file:
        file.writestr("mimetype", "application/epub+zip", zipfile.ZIP_STORED)
        file.writestr("META-INF/container.xml", CONTAINER)
        for name, data in (extra or {}).items():
            file.writestr(name, data)
        file.writestr("OEBPS/book.opf", opf)
        file.writestr("OEBPS/nav.xhtml", f'<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol>{links}</ol></nav></body></html>')
        for i, (name, body) in enumerate(chapters):
            file.writestr(f"OEBPS/c{i}.xhtml", f'<html xmlns="http://www.w3.org/1999/xhtml"><head><title>{name}</title><style>{css}</style></head><body>{body}</body></html>')
        for name, data in files.items():
            file.writestr(f"OEBPS/{name}", data, zipfile.ZIP_STORED)
    return out.getvalue()


def text(count):
    return "".join(f"<p>{paragraph()}</p>" for _ in range(count))


STYLES = """<h1>Every kind of text</h1><p>Plain, <b>bold</b>, <i>italic</i>, <b><i>both</i></b>, <u>underlined</u>, <s>struck out</s>,
<code>code</code>, <span class="sc">Small Capitals</span>, H<sub>2</sub>O and E=mc<sup>2</sup>. A note<a href="#n1"><sup>1</sup></a> and a
<a href="c1.xhtml">link to the next chapter</a>.</p><h2>Second level</h2><h3>Third level</h3><h4>Fourth level</h4>
<p class="center">Centred text</p><p class="right">Text on the right</p><p class="left">Text on the left, not justified. """ + paragraph() + """</p>
<blockquote><p>A quotation. """ + paragraph() + """</p><blockquote><p>A quotation inside it.</p></blockquote></blockquote>
<ul><li>First</li><li>Second<ul><li>Deeper<ul><li>Deeper still</li></ul></li></ul></li></ul><ol><li>One</li><li>Two</li><li>Three</li></ol>
<pre>def poem(line):
    if line:
        return "kept   exactly    as    written, even when it is far too long to fit on the screen of a phone"</pre>
<hr/><table><tr><th>Name</th><th>Year</th></tr><tr><td>Emma</td><td>1815</td></tr><tr><td>Persuasion</td><td>1817</td></tr></table>
<p>Averyveryveryveryveryveryveryveryveryveryveryveryveryveryveryveryveryveryveryveryveryverylongwordwithoutanybreak.</p>
<p>Emoji 📚🌙👩‍👩‍👧, accents café naïve Ærø, ligatures office fluffy, and symbols ½ ∑ → ♞.</p><p id="n1">1. The note itself.</p>"""
STYLE_CSS = ".sc{font-variant:small-caps}.center{text-align:center}.right{text-align:right}.left{text-align:left}"

ARABIC = "يولد جميع الناس أحرارا متساوين في الكرامة والحقوق. وقد وهبوا عقلا وضميرا وعليهم أن يعامل بعضهم بعضا بروح الإخاء."
HEBREW = "כל בני האדם נולדו בני חורין ושווים בערכם ובזכויותיהם. כולם חוננו בתבונה ובמצפון, לפיכך חובה עליהם לנהוג איש ברעהו ברוח של אחווה."


FB2 = """<?xml version="1.0" encoding="windows-1251"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink"><description><title-info>
<author><first-name>\u0410\u043d\u0442\u043e\u043d</first-name><last-name>\u0427\u0435\u0445\u043e\u0432</last-name></author>
<book-title>FictionBook: \u043f\u0440\u043e\u0431\u0430</book-title><coverpage><image l:href="#cover.jpg"/></coverpage><lang>ru</lang>
<sequence name="Recto Demo" number="1"/></title-info></description><body><title><p>FictionBook</p></title>
<epigraph><p>\u041a\u0440\u0430\u0442\u043a\u043e\u0441\u0442\u044c \u2014 \u0441\u0435\u0441\u0442\u0440\u0430 \u0442\u0430\u043b\u0430\u043d\u0442\u0430.</p><text-author>\u0410. \u0427.</text-author></epigraph>
SECTIONS</body><body name="notes"><section id="n1"><title><p>1</p></title><p>The note itself.</p></section></body>
<binary id="cover.jpg" content-type="image/jpeg">COVER</binary><binary id="p.jpg" content-type="image/jpeg">PICTURE</binary></FictionBook>"""

MARKDOWN = """---
title: "Markdown, Every Kind"
author: Recto Demo
---

# Markdown, every kind

Plain, **bold**, *italic*, ***both***, ~~struck out~~ and `code`. A [link to the table](#a-table), and a note.[^1]

## Lists

- First
- Second
  - Deeper
- [x] Done
- [ ] Not done

1. One
2. Two

## A table

| Name | Year |
|------|------|
| Emma | 1815 |
| Persuasion | 1817 |

## Code

```python
def poem(line):
    return "kept   exactly    as    written"
```

> A quotation.
>
> > One inside it.

***

<p>Some <b>HTML</b> in between, and <script>alert("nothing")</script> no scripts.</p>

[^1]: The note itself.

"""


def comic(pages, info="", suffix="jpg"):
    """pages: image bytes in reading order. Named so that sorting by letters alone would be wrong."""
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_STORED) as file:
        if info:
            file.writestr("ComicInfo.xml", f"<ComicInfo>{info}</ComicInfo>")
        for i, data in enumerate(pages):
            file.writestr(f"page {i + 1}.{suffix}", data)
        file.writestr("__MACOSX/._page 1.jpg", b"not a picture")
    return out.getvalue()


def rar(files):
    """A RAR 4 archive that stores its files without compression. files: name to bytes."""
    def header(kind, flags, body):
        rest = struct.pack("<BHH", kind, flags, len(body) + 7) + body
        return struct.pack("<H", zlib.crc32(rest) & 0xFFFF) + rest

    out = b"Rar!\x1a\x07\0" + header(0x73, 0, bytes(6))
    for name, data in files.items():
        size, label = len(data), name.encode()
        out += header(0x74, 0x8000, struct.pack("<IIBIIBBHI", size, size, 3, zlib.crc32(data), 0x50210000, 20, 0x30, len(label), 0o100644) + label) + data
    return out + header(0x7B, 0x4000, b"")


def scan(count, width, height):
    """A PDF of pictures without any text, as a scanner makes it."""
    pages = [Image.open(io.BytesIO(picture(width, height, f"Scan {i + 1}", 70))) for i in range(count)]
    out = io.BytesIO()
    pages[0].save(out, "PDF", save_all=True, append_images=pages[1:], resolution=300)
    return out.getvalue()


def drawn_pdf(pages):
    """pages: (width, height, content stream)."""
    objects = ["<</Type/Catalog/Pages 2 0 R>>", "", "<</Type/Font/Subtype/Type1/BaseFont/Times-Roman>>"]
    kids = []
    for width, height, content in pages:
        objects.append(f"<</Length {len(content)}>>stream\n{content}\nendstream")
        objects.append(f"<</Type/Page/Parent 2 0 R/MediaBox[0 0 {width} {height}]/Resources<</Font<</F 3 0 R>>>>/Contents {len(objects)} 0 R>>")
        kids.append(f"{len(objects)} 0 R")
    objects[1] = f"<</Type/Pages/Count {len(kids)}/Kids[{' '.join(kids)}]>>"
    out, offsets = b"%PDF-1.4\n", []
    for i, body in enumerate(objects):
        offsets.append(len(out))
        out += f"{i + 1} 0 obj\n{body}\nendobj\n".encode()
    table = "".join(f"{at:010} 00000 n \n" for at in offsets)
    return out + f"xref\n0 {len(objects) + 1}\n0000000000 65535 f \n{table}trailer<</Size {len(objects) + 1}/Root 1 0 R>>\nstartxref\n{len(out)}\n%%EOF".encode()


def printed(width, height, label, lines):
    body = "".join(f"0 -16 Td({sentence()[:max(width // 7, 4)]})Tj " for _ in range(lines))
    return width, height, f"BT/F 22 Tf 40 {height - 60} Td({label})Tj/F 11 Tf 0 -12 Td {body}ET"


def vector(width, height, count):
    """So many lines that drawing them takes a while."""
    lines = " ".join(
        f"{rng.random():.2f} {rng.random():.2f} {rng.random():.2f} RG {rng.randrange(width)} {rng.randrange(height)} m "
        f"{rng.randrange(width)} {rng.randrange(height)} {rng.randrange(width)} {rng.randrange(height)} {rng.randrange(width)} {rng.randrange(height)} c S"
        for _ in range(count))
    return width, height, f"0.3 w {lines}"


def pages_and_others(write, folder):
    """Comics, PDF, FictionBook and Markdown."""
    encoded = lambda data: base64.b64encode(data).decode()
    sections = "".join(
        f'<section><title><p>Section {i + 1}</p></title><p>{paragraph()}<a l:href="#n1" type="note">1</a></p><image l:href="#p.jpg"/>'
        f"<poem><stanza><v>{sentence()}</v><v>{sentence()}</v></stanza></poem>" + "".join(f"<p>{paragraph()}</p>" for _ in range(12)) + "</section>"
        for i in range(12))
    book = FB2.replace("SECTIONS", sections).replace("COVER", encoded(picture(600, 900, "FB2", 75))).replace("PICTURE", encoded(picture(900, 600, "FB2")))
    write("FictionBook.fb2", book.encode("cp1251", "xmlcharrefreplace"))
    zipped = io.BytesIO()
    with zipfile.ZipFile(zipped, "w", zipfile.ZIP_DEFLATED) as file:
        file.writestr("book.fb2", book.replace("FictionBook: ", "Zipped: ").encode("cp1251", "xmlcharrefreplace"))
    write("FictionBook, zipped.fb2.zip", zipped.getvalue())
    write("Markdown.md", MARKDOWN + "\n\n".join(f"## Part {i + 1}\n\n{paragraph()}\n\n{paragraph()}" for i in range(40)))

    info = "<Title>The First Issue</Title><Series>Recto Demo</Series><Number>1</Number><Writer>Recto Demo</Writer>"
    write("Comic.cbz", comic([picture(1400, 2100, f"Page {i + 1}") for i in range(30)], info))
    write("Comic in a RAR archive.cbr", rar({f"page {i + 1}.jpg": picture(1200, 1800, f"Page {i + 1}", 75) for i in range(12)}))
    write("Manga, right to left.cbz", comic([picture(1100, 1600, f"Page {i + 1}") for i in range(20)],
                                            "<Title>Right to Left</Title><LanguageISO>ja</LanguageISO><Manga>YesAndRightToLeft</Manga>"))
    write("Web comic, very long pages.cbz", comic([picture(800, 12000, f"Strip {i + 1}", 75) for i in range(6)]))
    write("Comic, huge and mixed pages.cbz", comic(
        [picture(*[(4000, 6000), (6000, 4000), (900, 1300)][i % 3], f"Page {i + 1}") for i in range(12)]))
    pages = [picture(1000, 1500, f"Page {i + 1}", 75) for i in range(6)]
    pages[2], pages[4] = pages[2][:4000], b"not a picture at all"
    write("Comic with damaged pages.cbz", comic(pages))

    write("Scan without text.pdf", scan(20, 1700, 2400))
    write("PDF, pages of every size.pdf", drawn_pdf([
        printed(612, 792, "Letter", 40), printed(1190, 842, "Wide", 40), printed(300, 2000, "Tall", 100), printed(90, 90, "Tiny", 2),
        printed(3400, 4800, "Poster", 250)] + [printed(420, 595, f"Small {i}", 28) for i in range(200)]))
    write("PDF, slow drawings.pdf", drawn_pdf([vector(612, 792, 60000) for _ in range(5)]))
    plain = drawn_pdf([printed(420, 595, "Secret", 20)])
    write("Damaged.pdf", plain[:len(plain) // 2])
    if shutil.which("qpdf"):
        (folder / "plain.pdf").write_bytes(plain)
        subprocess.run(["qpdf", "--encrypt", "secret", "secret", "256", "--", folder / "plain.pdf", folder / "PDF with a password.pdf"], check=True)
        (folder / "plain.pdf").unlink()


def main():
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)

    def write(name, data):
        (folder / name).write_bytes(data if isinstance(data, bytes) else data.encode())

    write("Huge pictures.epub", epub("Huge Pictures", [
        (f"Plate {i + 1}", f'<h1>Plate {i + 1}</h1><p>{paragraph()}</p><img src="p{i}.jpg" alt="Plate {i + 1}"/>{text(2)}') for i in range(24)
    ], files={f"p{i}.jpg": picture(*[(4000, 6000), (6000, 4000), (5000, 5000)][i % 3], f"Plate {i + 1}") for i in range(24)}))
    write("Picture book.epub", epub("Picture Book", [
        ("All pictures", "".join(f'<p>{sentence()}</p><img src="s{i}.jpg" alt="Picture {i + 1}"/>' for i in range(150)))
    ], files={f"s{i}.jpg": picture(900, 700, f"{i + 1}", 80) for i in range(150)}))
    write("A thousand chapters.epub", epub("A Thousand Chapters", [
        (f"Chapter {i + 1}: {sentence()[:40]}", f"<h1>Chapter {i + 1}</h1>{text(4)}") for i in range(1000)
    ], nested=True))
    write("One endless chapter.epub", epub("One Endless Chapter", [("The only chapter", "<h1>The only chapter</h1>" + text(12000))]))
    write("One endless paragraph.epub", epub("One Endless Paragraph", [("Breathless", f"<p>{' '.join(sentence() for _ in range(6000))}</p>")]))
    write("Every kind of text.epub", epub("Every Kind of Text", [("Styles", STYLES), ("After the link", "<h1>You followed the link</h1>" + text(6))], css=STYLE_CSS))
    write("Right to left.epub", epub("من اليمين إلى اليسار", [
        ("العربية", '<h1>العربية</h1>' + f'<p dir="rtl">{" ".join([ARABIC] * 3)}</p>' * 20),
        ("עברית", '<h1>עברית</h1>' + f'<p dir="rtl">{" ".join([HEBREW] * 3)}</p>' * 20),
    ], language="ar"))
    write("No cover, no author.epub", epub(
        "A Book With No Cover, No Author and a Title So Long That It Cannot Possibly Fit on Two Lines of Any Shelf, However Wide", [("Only", text(30))],
        author="", cover=False))
    write("One sentence.epub", epub("One Sentence", [("All of it", "<p>The end.</p>")]))
    write("Damaged.epub", (folder / "Every kind of text.epub").read_bytes()[:9000])
    encryption = '<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><EncryptedData xmlns="http://www.w3.org/2001/04/xmlenc#"><CipherData><CipherReference URI="OEBPS/c0.xhtml"/></CipherData></EncryptedData></encryption>'
    write("Locked by DRM.epub", epub("Locked by DRM", [("Locked", text(3))], extra={"META-INF/encryption.xml": encryption}))
    write("Twenty megabytes of text.txt", "\n\n".join(paragraph() for _ in range(64000)))
    write("Old encoding.txt", ("Un café très cher, à l’époque : 5 €. «Ça alors!» dit-il, étonné.\n\n" * 200).encode("cp1252"))
    write("Empty.txt", "")
    pages_and_others(write, folder)


main()
