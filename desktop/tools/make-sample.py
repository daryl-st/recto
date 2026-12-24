#!/usr/bin/env python3
"""Makes a small EPUB with everything the typesetter should cope with.

Usage: make-sample.py <file.epub>
"""
import struct
import sys
import zipfile
import zlib


def png(width, height, color):
    """A picture with a soft slope from one color to paper."""
    rows = b""
    for y in range(height):
        share = y / height
        pixel = bytes(int(c * (1 - share) + 245 * share) for c in color)
        rows += b"\0" + pixel * width
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


LONG = ("The lamp stood at the edge of the desk, and its light fell on the open book and on nothing else. "
        "Outside, somebody was walking home; the steps came near, hesitated, and went on. She turned the page. ")

ONE = f"""<h1>The Lamp</h1>
<p>{LONG}</p><p>{LONG * 2}</p>
<p>Some words are <b>bold</b>, some <i>italic</i>, some <b><i>both</i></b>, some <u>underlined</u>, and some
<s>struck out</s>. Water is H<sub>2</sub>O, the area x<sup>2</sup>, and code looks <code>like_this()</code>.
A note<a href="notes.xhtml#n1"><sup>1</sup></a> waits at the end, and <a href="two.xhtml#wide">a link</a> leads on.</p>
<h2>A list</h2>
<ul><li>First, something short.</li><li>Then something longer: {LONG}</li></ul>
<ol start="9"><li>Nine</li><li>Ten</li><li>Eleven, with a second line to see where it begins: {LONG}</li></ol>
<blockquote><p>{LONG}</p></blockquote>
<hr/>
<p>{LONG * 3}</p>
<h2>A picture</h2>
<p><img src="wide.png" alt="A slope"/></p>
<p>{LONG * 3}</p>
<pre>fn main() {{
    println!("Hello");
}}</pre>
<p>{LONG * 4}</p>"""

TWO = f"""<h1>Other Scripts</h1>
<p dir="rtl">אבא הלך לבית הספר עם Alice Smith בבוקר, ואז חזר הביתה לאכול ארוחת צהריים טובה מאוד עם כל המשפחה שלו ליד השולחן הגדול.</p>
<p dir="rtl">كانت الليلة هادئة، وكان ضوء المصباح يقع على الكتاب المفتوح وحده. ثم قلبت الصفحة وبدأت تقرأ من جديد حتى الصباح.</p>
<p>{"吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。何でも薄暗いじめじめした所でニャーニャー泣いていた事だけは記憶している。" * 2}</p>
<p>Ελληνικά, кириллица, tiếng Việt, čeština, íslenska: all in one line.</p>
<h2 id="wide">A tall picture</h2>
<p><img src="tall.png" alt="Tall"/></p>
<p>{LONG * 5}</p>"""

NOTES = """<h1>Notes</h1><p id="n1"><a href="one.xhtml">1.</a> A lamp with a green shade, of the kind
that libraries used to have. She had bought it from one that was closing.</p>"""

PAGE = '<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>x</title></head><body>{}</body></html>'
FILES = {"one": ("The Lamp", ONE), "two": ("Other Scripts", TWO), "notes": ("Notes", NOTES)}

with zipfile.ZipFile(sys.argv[1], "w") as book:
    book.writestr("mimetype", "application/epub+zip")
    book.writestr("META-INF/container.xml", '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0">'
                  '<rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
    items = "".join(f'<item id="{n}" href="{n}.xhtml" media-type="application/xhtml+xml"/>' for n in FILES)
    spine = "".join(f'<itemref idref="{n}"/>' for n in FILES)
    book.writestr("book.opf", '<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">'
                  '<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">recto-sample</dc:identifier>'
                  '<dc:title>A Book of Everything</dc:title><dc:creator>Recto</dc:creator><dc:language>en</dc:language></metadata>'
                  f'<manifest>{items}<item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>'
                  '<item id="w" href="wide.png" media-type="image/png"/><item id="t" href="tall.png" media-type="image/png"/>'
                  f'</manifest><spine>{spine}</spine></package>')
    links = "".join(f'<li><a href="{n}.xhtml">{title}</a></li>' for n, (title, _) in FILES.items())
    links += '<li><a href="two.xhtml#wide">A tall picture</a></li>'
    nav = PAGE.replace("<html ", '<html xmlns:epub="http://www.idpf.org/2007/ops" ').format(f'<nav epub:type="toc"><ol>{links}</ol></nav>')
    book.writestr("nav.xhtml", nav)
    for name, (_, body) in FILES.items():
        book.writestr(f"{name}.xhtml", PAGE.format(body))
    book.writestr("wide.png", png(900, 300, (168, 73, 42)))
    book.writestr("tall.png", png(500, 1400, (63, 110, 106)))
