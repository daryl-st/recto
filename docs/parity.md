# Feature parity with other reading apps

December 15, 2026. Stage 6 ends when every line here is checked. The list comes from the features in requirement.md (Section 6) and from what Moon+ Reader, ReadEra, KOReader and Librera offer. ReadEra, KOReader and Librera were tried on the phone on December 14 (`docs/comparison.md`). Moon+ Reader was not installed: its features are taken from its own description. The full teardown planned for Stage 0 was never written; this list takes its place for features, and `docs/comparison.md` for speed.

Marks: **yes** Recto has it. **differs** Recto does it another way on purpose. **no** missing. **out** left out on purpose, as it needs the network, an account, or goes against the principles in requirement.md.

## Opening and finding the way

| Feature | Recto |
|---|---|
| EPUB, MOBI, AZW3, FB2, TXT, Markdown, PDF, CBZ, CBR | yes |
| Opening books from other apps and file managers | yes |
| Contents, chapter jumps, a scrubber | yes |
| Back after a link or a footnote | yes |
| Footnotes over the page | yes |
| Exact place kept on reopening | yes |
| Go to a page number | differs: places are not pages; the scrubber shows "12 of 340" for PDFs and comics |
| Time left in the chapter or the book | no |
| DjVu, DOCX, RTF, CHM | out for now: not in the format list of requirement.md |

## Look

| Feature | Recto |
|---|---|
| Font, size, line spacing, margins | yes |
| Own fonts | yes |
| Themes, including dark and true black | yes: Paper, Sepia, Dusk, Night, and Auto |
| Publisher styling or our own | yes: "Keep the book's own layout" |
| A look for one book | yes |
| Hyphenation | yes, with justified text, in the book's language |
| Left-aligned text instead of justified | no: text is justified unless the book says otherwise |
| Paragraph spacing and first-line indent as settings | differs: follow the book, or our defaults |
| Colors chosen freely, background pictures | out: a few good themes instead |

## Reading

| Feature | Recto |
|---|---|
| Turning by touch, swipe and keys | yes |
| Scrolling instead of pages | yes |
| Volume keys | yes |
| Touch either side to go forward | yes |
| Tap zones in a grid, each with its own action | differs: one switch instead of a grid |
| Brightness along the edge | yes |
| Auto-scroll | yes |
| Reading aloud with the sentence marked | yes, with the phone's own voice |
| Sleep timer for reading aloud | no |
| Screen orientation lock in the app | no: the phone's own lock is used |
| Keep the screen on while reading | differs: on during auto-scroll only; the phone's timeout otherwise |
| PDF: zoom, crop margins, reflow | zoom yes; crop and reflow no (reflow is planned for later, D6) |
| Comics: right to left, double pages | right to left yes; double pages no |

## Library

| Feature | Recto |
|---|---|
| Folders read in place, covers | yes |
| Sorting, filters by state and format | yes |
| Series and authors | yes |
| Collections | yes |
| Search across all books | yes |
| Online catalogs (OPDS), cloud drives | out: need the network |

## Marks and words

| Feature | Recto |
|---|---|
| Bookmarks, highlights in four colors, notes | yes |
| All marks of a book and of the library | yes |
| Export to Markdown | yes |
| Copy a passage | yes |
| Share a passage with another app | no |
| Translate through another app | no |
| Meaning of a word, offline | yes, English |
| Wikipedia, online dictionaries | out: need the network |
| Dictionaries in other languages | out for now (Section 14, December 14) |

## Data

| Feature | Recto |
|---|---|
| Backup and restore in one file | yes |
| Reading time per day | yes |
| Detailed statistics (pages a minute, charts per book) | differs: a quiet week view per book |
| Sync between devices | Stage 7 |
| Bringing places and notes from other apps | Stage 7 |

## Open

Eight lines are "no". They need a decision before Stage 6 ends:

1. Time left in the chapter or the book
2. Left-aligned text
3. Sleep timer for reading aloud
4. Orientation lock in the app
5. Share a passage
6. Translate through another app
7. PDF: crop margins
8. Comics: double pages
