# Stage 6 measurements

December 15, 2026. Benchmark build on a Galaxy S21 Ultra (Android 15). A fast phone: the low-end budgets remain unproven.

## What was added

- **Backup and restore.** One JSON file with the library, places, marks, collections and settings (`docs/backup.md`).
- **Turning pages.** Volume keys, and touching either side to go forward for one-handed reading.
- **Brightness.** Sliding along the left edge changes it for Recto only.
- **Reading time.** Kept per book and day, and shown quietly as a week with the marks.
- **Reading aloud.** The phone's own voice reads from the page on screen, marks the sentence it reads and turns pages by itself. It goes on with the screen off, from a notification with pause and stop, and headphone buttons work. It stops for calls and other sounds, and after a set 15, 30 or 60 minutes.
- **A look for each book.** "Use this look for this book only" keeps the font, size and the rest for that book.
- **Own fonts.** Font files are chosen from the phone. A family of several files becomes one font, and files that are not fonts are left out with a word about it.
- **Scrolling by itself.** Twelve speeds, paused by touching.
- **Smaller additions.** Pages left in the chapter, sharing a passage (which also reaches translators), text with a ragged edge, keeping the screen turned one way, cutting off the white edges of PDF pages, and two comic pages side by side when the phone is sideways.
- **Comics.** A real compressed CBR is read page by page.

Hyphenation was already in place: justified text is divided by words, in the book's language.

New settings: "Justify text", "Keep the screen turned this way" and "Cut off white edges". All three are under "More", or in the sheet for PDFs, so the first sheet looks as before.

## Feature parity

`docs/parity.md` lists what Recto and the other apps offer. Every line is checked.

## Measurements

| | Budget | Measured |
|---|---|---|
| Cold start to library | 300 ms | 166 ms (median of seven) |
| Tap to first page, opened before | 150 ms | 31 ms |
| Opening a book directly, the user's own Recto | 400 ms | 216 ms |
| Memory, book opened directly | 150 MB | 83 to 85 MB, 98 MB for a CBR |
| Memory, after the library was shown | 150 MB | 136 to 142 MB, steady over five reopenings; 140 MB in the rerun |
| Scrolling by itself | no dropped frames | 413 frames, none late, 6 ms at the 99th percentile |
| Voice ready to read | none | 862 ms |
| Real CBR | 400 ms first page | 165 ms; later pages 49 to 66 ms |

Memory after the library was shown is higher because covers are kept (at most 16 MB) and Android's graphics take their share. It does not grow when books are opened again and again.

## Size

| | |
|---|---|
| APK, two ABIs | 32.2 MB |
| arm64 only, as installed | about 21.8 MB |
| Download from the store, arm64 | about 15.3 MB |

Of the native part (9.8 MB), MuPDF and its C libraries are about 5.2 MB. The dictionary is 7.5 MB. Building MuPDF for size would save about 0.5 MB, so it stays as it is, with the names in the dictionary and the CJK tables (decided December 15).

## Tried on the phone

All 66 instrumented tests pass. On the phone: pages left in a chapter, sharing, the sleep timer, text with a ragged edge, the screen turn lock, white edges cut off a PDF (selecting and zooming line up), two comic pages sideways (turning and zooming), and reading aloud in a PDF and in scroll mode, for both EPUB and PDF.

## Not done yet

- In a PDF the voice also reads the running head at the top of each page (fixed in Stage 7)
- The sleep timer was seen counting, not running out
- Measurements on a low-end phone
