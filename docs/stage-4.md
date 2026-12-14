# Stage 4 measurements

December 14, 2026. Benchmark build on a Galaxy S21 Ultra (Android 15). A fast phone: the low-end budgets remain unproven.

## Formats

| Format | How it is read |
|---|---|
| FB2, also zipped | Text that flows, like EPUB |
| Markdown | Text that flows, with tables, notes, task lists and front matter |
| MOBI, AZW3 | Text that flows; both older and newer Kindle files, without DRM |
| CBZ, CBR | Pages of images; right to left if the comic says so or the reader chooses it |
| PDF | Pages drawn by MuPDF, with search, highlights, notes, links and contents |

Fixed pages turn or scroll, and enlarge by pinching or with two taps. Comics made of very long strips always scroll.

## Budgets

| Metric | Budget | Stage 3 | Now |
|---|---|---|---|
| Cold start until the books are visible | 300 ms | 159 ms | 169 ms |
| Tap to first page, EPUB | 150 ms | 44 ms | 47 ms |
| Memory while reading, EPUB | 150 MB | 137 MB | 101 MB |
| APK, two ABIs | none | 13.6 MB | 24.3 MB |

The growth is mostly MuPDF. The core for one ABI is now 9.7 MB (arm64) or 10.2 MB (x86_64).

## Fixed pages

| Book | First page | UI thread per frame, median and worst | Memory after 10 turns |
|---|---|---|---|
| PDF, textbook of 292 pages | 89 ms | 1.3 ms, 11.3 ms | 145 MB |
| PDF, scan of 1700 by 2400 pixels | 215 ms | 1.0 ms, 2.4 ms | 133 MB |
| CBZ, pages of up to 24 megapixels | 101 ms | 1.0 ms, 2.5 ms | 128 MB |

Turning pages missed no frame at 60 Hz. The scan misses the 150 ms budget for the first page: decoding each picture takes about 115 ms.

## Damaged files

- The core was given 2,200 randomly damaged copies of 11 books, covering every new format except CBR. None crashed or hung it. The slowest took 2.4 s, repairing a PDF.
- A damaged page in a comic says so, and the other pages still open. A picture that is cut off after its start shows as an empty page.
- Files with DRM or a password say why they do not open.
- A PDF page of 60,000 curves takes more than 12 seconds to draw. It shows a note meanwhile, and leaving the page stops the drawing. Covers are given 1.5 seconds.

## Checks

64 unit and 6 integration tests of the core, and 38 tests on the phone, all pass. The merged manifest does not ask for INTERNET.

## Not done yet

- CBR was only tried with archives made for testing, which are not compressed. Compressed ones, old RAR 2 files and solid RAR 4 archives are untested or not supported
- Pinching was not tried by script, as `adb` has no second finger; zooming was tested with two taps
- Entering a password for a PDF
- PDF text as flowing text, which section 7.3 leaves for later
- Measurements on a low-end phone, and the competitor teardown
