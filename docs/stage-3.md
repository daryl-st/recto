# Stage 3 measurements

December 13, 2026. Benchmark build on a Galaxy S21 Ultra (Android 15). A fast phone: the low-end budgets remain unproven.

The library is a set of 31 demo books: 17 real ones in six languages, and 14 made with `tools/make-demo-books.py` to be difficult.

## Search

| Metric | Measured |
|---|---|
| First result in a new library, before indexing | 26 ms |
| All results there, reading unindexed books in full | 0.6 s |
| Indexing all 31 books, in the background | 6 to 7 s |
| A word found in every book ("the"), first result | 39 ms |
| The same, first 25 books | 0.7 s |
| Inside the complete Shakespeare, first 1,000 places | 55 ms |
| Inside 16 MB of plain text, first 1,000 places | 43 ms |
| Inside one chapter of 12,000 paragraphs | 102 ms |

Typing pauses for 140 ms before a search starts; that is not included.

## Budgets

| Metric | Budget | Measured |
|---|---|---|
| Cold start until the books are visible | 300 ms | 159 ms |
| Tap to first page | 150 ms | 44 ms |
| Memory while reading | 150 MB | 137 MB |
| APK, two ABIs | none | 13.6 MB, up from 13.0 MB |

Turning highlighted pages takes the UI thread 0.7 ms per frame (median). Dragging a selection handle takes 7 to 8 ms.

These difficult books miss the budgets:

| Book | First page | Memory after 15 quick turns |
|---|---|---|
| One paragraph of 6,000 sentences | 305 ms | 180 MB |
| One chapter of 12,000 paragraphs | 231 ms | 190 MB |
| 24 pictures of up to 25 megapixels | 186 ms | 182 MB |
| 16 MB of plain text | 185 ms | 226 MB |

They were opened one after another without a restart, so each memory figure includes what earlier books left behind.

## Tried on the phone

- Highlights stay on the same words after changing the font size and switching between pages and scrolling.
- A selection can continue onto the next page, and in scroll mode for as long as the finger stays at the edge.
- Words are marked exactly in justified, hyphenated and Arabic text. Tests compare this with the drawn pixels, also for Hebrew.
- Looking up a search result or a note does not lose the reading place.
- Notes survive a lost file, can be removed and brought back, and export to Markdown with exact places.
- Damaged, protected and empty books say what is wrong.

## Not done yet

- Measurements on a low-end phone, and the competitor teardown
- Selecting text with TalkBack; only bookmarks have an action there
- Searching inside notes, and the JSON export of section 7.6, which waits for D9
