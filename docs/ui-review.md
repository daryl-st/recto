# UI review

A tour of every screen in Recto test on December 15, in Sepia, Paper, Dusk and
Night. Screenshots are not kept in the repo. Nothing here is decided yet.

## What already works

- The reading page: calm, the chrome stays out of the way, and the page's own
  footer (chapter, pages left, percent) is quiet.
- The four themes are warm, dark ones included; the accent holds in each.
- The selection menu: the definition on top, four colors, four actions.
- The notes list: color bars, quotes in the book's type, the place below.
- The Reading page: plain numbers first, small charts, nothing shouting.

## Problems

### Shelf

1. The "continue" card uses the file's raw title at a very large size: "The
   Project Gutenberg eBook #33283: Calculus Made Easy, 2nd E…" fills four lines.
2. The header row has four bare icons (Reading, Notes, Search, Sort). The
   Reading icon looks like an equalizer; nothing says what any of them is.
3. "Add books" is a large pill that covers titles at the bottom of the grid.
4. Books with a made-up cover show their title twice, on the cover and under it.
5. The line under a title is sometimes the author and sometimes the percent.
6. PDF and comic covers are their first page: a bright white page or a
   textured green block, harsh in the dark themes.
7. When the shelf scrolls, books slide under the clock and battery with no
   background behind them.

### Home pages and sheets

8. Search starts as a blank page with no hint of what it searches.
9. Search results start and stop mid-sentence with no "…", and the number next
   to each book (90, 14, 18) is not explained.
10. Every note has a large ✕, which is noisy and easy to hit.
11. "Add books" holds everything else too: folders, backup, importers and sync.
    It is the app's settings page in disguise.
12. Rows of chips that run off the side are cut mid-word ("Serie", "Libera").
13. A book's details sheet has no cover and starts with numbers.

### Reader

14. "More" turns the appearance sheet into a full-screen list of 12 switches,
    mixing how this book looks with how the app behaves.
15. Line spacing and margins are numbers (3, 2) that mean nothing by themselves.
16. The "Auto" theme sample is dark, so it looks like a fifth dark theme.
17. (Checked: the theme button does have its TalkBack label.)
18. The bottom bar repeats the chapter and percent that the footer already shows.
19. Justified text leaves wide gaps in some lines even with hyphenation on, as
    lines at this size hold only about 40 letters.

## Proposals

- Shelf: a smaller "continue" card with a cleaned-up title; three labelled
  places (Shelf, Notes, Reading) and search in the header; "Add books" as a
  small button in the header or at the end of the shelf; no title under a
  made-up cover; one consistent line under each title; first-page covers dimmed
  in dark themes; a background behind the status bar.
- Settings: a real Settings page from the shelf, holding folders, backup,
  importers, sync and the set-once reading behavior (volume keys, tapping
  either side, brightness edge, screen turn lock). The appearance sheet keeps
  only how the page looks: size, font, theme, spacing, margins, justify,
  scroll, the book's own layout, and this book only.
- Spacing and margins shown as small pictures (tight, normal, loose), not numbers.
- Notes: delete by swiping or from the note, not a ✕ on every row.
- Search: a one-line hint when empty; "…" around results; "90 found" spelled out.
- Chip rows: fade the edge, or wrap.
- Justified text: allow slightly tighter word spacing before stretching, or
  default to ragged right below a certain line length.

## Done, December 15

- A Settings page from the shelf: folders, adding books, what happens while
  reading (volume keys, touching either side, brightness edge, how the screen
  turns), sync, backup and other apps, each on a card of its own. The reader's
  sheets keep only how the page looks.
- Shelf, Notes and Reading share a row of named places at the top, with search
  and Settings beside it.
- "Add books" is a dashed place at the end of the shelf; its sheet only adds a
  folder or a book.
- The book being read is a smaller card; titles lose "The Project Gutenberg
  eBook #…:" everywhere; the author is always under the title; progress is a
  line on the cover and a finished book has a tick; covers are dimmed in the
  dark themes.
- Line spacing and margins are named (Normal, Wide), and the Auto theme sample
  is half light, half dark.
- The Reading page: the last seven days large, against the week before, with a
  bar for each day; goals as rings; speed and books this year as two tiles;
  the month as a calendar shaded by reading, with a cover on the day a book was
  finished; the year as a square for each day; finished books as covers, and
  the books read the most with a bar each. Charts grow in once, and moving
  between months or years slides.

Later the same day: search says what it looks through and marks cut
sentences with "…" and counts as "90 found"; a note is removed by pressing
and holding it, which asks once in place; rows of chips fade at the edge; a
book's details start with its cover and show time, days and speed as three
figures; justified text hyphenates more freely (first page 44 ms, within
budget). The bottom bar (18) stays: it covers the page's footer while shown,
so nothing appears twice.
