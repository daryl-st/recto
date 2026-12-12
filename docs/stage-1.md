# Stage 1 measurements

December 13, 2026. Benchmark build on a Galaxy S21 Ultra (Android 15, 1080x2400 at 120 Hz). As in Stage 0, this is a fast phone and proves nothing about the low-end target.

| Metric | Budget | Measured |
|---|---|---|
| Cold start to library | 300 ms | 122 and 139 ms (two medians of 7) |
| Tap to first page, just after install | 400 ms | 184 ms, deep inside a 112-page stretch of chapter |
| Tap to first page, later | 150 ms | 25 ms (Alice), 42 ms (Pride and Prejudice), medians of 5 |
| Text size change | 100 ms | 17 to 20 ms until the new page is laid out (4 changes), drawing not included |
| Memory while reading | 150 MB | 95 to 115 MB, once 149 MB right after opening an illustrated book five times |
| APK, two ABIs | none | 12.4 MB, up from 7.0 MB |
| UI thread work per frame | 8.3 ms | page turn 0.8 ms, scrolling 1.3 ms (medians; a few frames reach 27 ms) |
| Frames shown per second | 120 | 60, see below |

Run `tools/measure.sh` to repeat the cold start, first page and memory rows.

## Page turns at 60 frames a second

The late frames seen in Stage 0 are explained in part. The screen runs at 120 Hz, but a new frame reaches it every 16.7 ms. Almost all the time in between is spent waiting for a free buffer (15 ms), not working. Samsung's launcher and system UI show the same 16.7 ms spacing in their own frame history on this phone, so the limit is not specific to Recto. Asking for a high frame rate through Compose was accepted by the system and changed nothing, so it was removed.

Why the phone does this is not known. It was charging and reported moderate thermal throttling during the test. Repeat on another phone before closing D2.

## Screen readers

The reading page exposes its text, with actions for the next and previous page. In scroll mode each tile is readable and the list is scrollable. Fonts, themes and switches report their state. This was checked through the accessibility tree; nobody has yet read a book with TalkBack.

## Not done yet

- Measurements on a low-end phone
- Teardown of Moon+ Reader, ReadEra and KOReader
- Battery measurements
- Moving a book's file and reopening it is covered by core tests, not tried on the phone
