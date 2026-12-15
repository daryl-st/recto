# Stage 7: Switching and portability

December 15, 2026. Goal from requirement.md: moving from another app takes a few taps with history intact, and moving out is just as easy.

## What was added

- **Sync through a folder** (`data/Sync.kt`, `core/src/sync.rs`, format in `docs/sync.md`). You choose a folder that Syncthing or a similar app keeps the same on each device. Each Recto writes only its own file, `recto-<id>.json`, and reads the others'. Reading places, finished marks and annotations follow; what changed last wins. Recto still asks for no network permission.
- **Ids for annotations.** Every annotation now has an id that is the same on every device, plus the time it last changed. Removed annotations are remembered, so syncing cannot bring them back. Backups carry the id and the change time too (`docs/backup.md`).
- **Importers** (`core/src/import/`, `data/Migration.kt`), in "Add books" under "Coming from another app":
  - **KOReader:** reads the `.sdr` folders next to the books, or in KOReader's own folder. Recto first looks in its own book folders and asks for a folder only if none are found there. It reads the current layout of those files, `annotations`, and the one used before 2024, `highlight` and `bookmarks`.
  - **ReadEra:** reads its `.bak` backup, both `library.json` and the newer `docs_N.json`.
  - **Moon+ Reader:** reads its `.mrpro` or `.mrstd` backup: the `notes` table in `mrbooks.db`, plus places from `.po` files or `positions10.xml`. The database is opened read-only, with untrusted-schema protection on.
- **How things find their place.** A highlight is found again by its own words. Case, spacing, soft hyphens and curly or straight quotes don't matter. The chapter and position the other app gives only choose between several matches. A long highlight is found by its start and ended at its last words. Reading places and bookmarks go to the start of the paragraph at the chapter and position given. Books are matched by file name, and size when known, otherwise by title and author.
- **Importing again adds nothing twice.** An imported annotation's id comes from the app, its time and its text. A place is taken only if it was read later in the other app than in Recto.
- `cargo run --release --example import -- <file> <book>` shows what would come over.

## Decisions

- D9 decided by the user: one file per device in a synced folder, not files next to each book (requirement.md, Section 11 and Section 14).

## Tried on the phone

All in Recto test, with sample files in `Download/Recto stage 7` (left there for testing by hand):

- **App tests:** 66 tests on the phone, no failures.
- **KOReader:** Recto found nothing in its own folders and opened the folder picker. After the folder was chosen, Sherlock Holmes moved from 12% to 31%, and its two highlights and one bookmark came over with their colors and note. The highlight is drawn on exactly the right words in the book.
- **ReadEra and Moon+:** both highlights with their notes, a bookmark, and the reading places came over. Importing ReadEra a second time said "From 1 book: nothing new."
- **Sync:** a file from a pretend second device moved Brothers Karamazov to Chapter IV and added its highlight. Recto test wrote its own file. Removing the highlight was written to that file when the app went to the background. When the other device then wrote a later place and a new highlight, both came over, and the removed highlight stayed removed. The sync sheet shows "Synced at 3:05 PM".
- **Budgets, rerun:** cold start 137 ms (300), tap to first page 47 ms (150), memory while reading 145 MB (150).

## Later on December 15

- **Memory while reading: 145 MB down to 113 MB.** The cover grows into the page through a clip with the cover's unequal corners. Drawing that clip took a mask the size of the screen, and it stayed for as long as the book was open: about 30 MB of native memory and 15 MB of textures. The clip now has equal corners while the cover moves. A book opened straight from another app was never affected (about 80 MB).
- **Reading a PDF aloud skips running heads and page numbers.** A first or last line counts as a running head when a page one or two away has one in the same place, numbered as far apart as the pages are ("SOME OTHER INTEGRALS 199" two pages before "DOUBLE INTEGRALS 201"), or the same words apart from the number. A letter after a sign, as in "x + C.", no longer counts as an initial, so a page of formulas is split into sentences. Tried on two pages of the calculus book.
- **Sync between two apps.** A third copy, "Recto two" (`com.ryuk.recto.two`, built with `-Pcopy=two`), was given the demo books folder and the same sync folder as Recto test. It took Recto test's reading places at once (calculus 72%, Sherlock Holmes 31%) and Karamazov's highlights, without the one removed earlier. A green highlight and three page turns made in Recto two reached Recto test, and a highlight removed in Recto test disappeared from Recto two.
- **Fixed: a book left open did not show what a sync brought.** Its highlights and bookmarks are now read again after a sync changes something. Its place is left alone, so the page does not jump while it is being read; the place that is read last wins as before.
- **Budgets, rerun:** cold start 141 ms (300), tap to first page 45 ms (150), memory while reading 113 MB (150). App tests: 70, no failures.

## Not done yet

- **Real files from the other apps.** The ReadEra and Moon+ readers follow how others have described those formats; only made-up samples were tried. A real ReadEra backup from the phone should be checked next. The KOReader format is well known, but it too has only been tried with a made-up file.
- **Sync between two real devices** has been tried only between two copies of Recto on one phone, through a real folder. Two phones, and a folder kept in step by another app such as Syncthing, are still to be tried.
- **Places from other apps are close, not exact:** at most the start of the right paragraph. Highlights are exact.
- **Other apps are not added to:** moving out of Recto goes through the backup, the sync file and the Markdown export, which are all documented. There is no export in other apps' formats.
