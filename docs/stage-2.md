# Stage 2 measurements

December 13, 2026. Benchmark build on a Galaxy S21 Ultra (Android 15). A fast phone: the low-end budgets remain unproven.

## A library of 3,000 books

Made with `tools/make-library.py`: 140 MB of small EPUBs in 40 folders, most with covers, a few damaged. Real books are larger, but a scan reads only the metadata and the cover.

| Metric | Goal | Measured |
|---|---|---|
| All books on the shelf, by file name | within seconds | 2.0 s |
| All titles and covers read | none | 37 s, in the background |
| Looking for changes at launch | none | 1.7 s, in the background |
| Cold start until the books are visible | 300 ms | 133 to 140 ms (7 runs) |
| UI thread work per frame, hard scrolling | 8.3 ms | median 1.7 ms, 3 of 480 frames over 8.3 ms |
| Memory while scrolling hard | none | 170 MB, falling afterwards |

Scrolling was measured before the last changes to the cover cache.

## Budgets with a small library

| Metric | Budget | Measured |
|---|---|---|
| Cold start until the books are visible | 300 ms | 137 ms |
| Tap to first page | 150 ms | 44 ms |
| Memory while reading | 150 MB | 129 MB |
| APK, two ABIs | none | 13.0 MB, up from 12.4 MB |

Cold start in `docs/stage-1.md` counted the first frame, which could still be empty. `tools/measure.sh` now waits for the books. The Stage 1 build takes 140 to 190 ms by that measure.

## Tried on the phone

- A book whose file was moved and renamed keeps its place, finished mark and collection.
- New files appear and deleted ones leave. Opening a file deleted a moment ago shows a message.
- Removing a folder empties the shelf of its books. Upgrading from Stage 1 kept all books, places and covers.
- Pictures no longer shimmer during a page turn: they are decoded to their exact size and pages move by whole pixels. Four points of a turn were compared, with no pixel different.

## Not done yet

- Measurements on a low-end phone, and the competitor teardown
- Folders on an SD card, and a folder that becomes unreachable
- Finding a book by typing its name: part of search, Stage 3
