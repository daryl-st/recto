#!/usr/bin/env python3
"""Writes a small set of difficult books for trying Recto by hand.

    tools/make-demo-books.py <folder>

Each one strains something different; its title says what.
"""
import io
import random
import sys
import zipfile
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


main()
