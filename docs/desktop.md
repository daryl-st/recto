# Recto on the desktop

Plan, December 24, 2026. Branch `desktop`. The toolkit is GPUI, chosen by the user after Stage 1 (D12 in `requirement.md`).

Order of systems: Arch with niri first, then KDE and GNOME, then Windows. All three are kept in mind from the first line of code.

## What we start with

- `core/` has no Android code in it and no system-specific code. It builds on this PC and passes its 102 tests. Only `ffi/` is tied to Unix, and the desktop does not need it: it calls the core directly.
- Done already in the core: all formats, the library database, search, notes, reading stats, backup, sync, the dictionary, import from other apps.
- Missing: laying out text. On the phone Android does it (D3). The desktop needs its own typesetter in Rust, whatever toolkit is chosen.
- Written in Kotlin and needed again: scanning folders, the reading clock, counting words, when to sync, sorting the shelf, settings, the 13 themes.

## Toolkits compared

What Recto needs, most important first: beautiful text that we control glyph by glyph, a fast start and little memory, a look of our own, native Wayland, Windows, typing in any language, screen readers, and a license that fits the AGPL.

| | For Recto | Against Recto | License |
|---|---|---|---|
| **GPUI 0.3** (Dec 9, 2026) | Draws single glyphs where we say; made for a large text app (Zed) that ships on Linux and Windows; Wayland and X11; styling in code suits a look of our own | Before 1.0, changes often; the standalone release is two weeks old; few widgets included; screen reader support new and partial; always includes its own small HTTP interface, though none of the common network libraries turned up in its lock file (to check in Stage 1) | Apache-2.0 |
| **iced 0.14** (Dec 2025) | Simple, clear structure; Wayland, X11 and Windows; a canvas and own widgets for the page; small set of dependencies | Before 1.0, about a year between releases; no screen reader support; keyboard focus is weak | MIT |
| **Slint 1.19** | Stable since 1.0; screen readers; live preview of the interface | No drawing of single glyphs: the page would be a picture placed in the window; its own language to learn; the widgets have a stock look | GPL-3.0 option fits |
| **Xilem / Masonry 0.5** | Same people as Parley, the text library we want; the best screen reader base | Calls itself alpha; hardly used yet | Apache-2.0 |
| **GTK 4** | Mature; good text and screen readers on Linux | Looks like GNOME everywhere; foreign and heavy to ship on Windows | MIT bindings, LGPL library |
| **egui 0.38** | Quickest to write; very active | Made for tools; weak at mixed-direction text and fine typography | MIT or Apache-2.0 |
| **Tauri / web view** | HTML lays out text for us | A different browser engine on each system, so pages break differently; heavier in memory | MIT or Apache-2.0 |
| **Compose Multiplatform** | Some Kotlin screens could be reused | Brings a Java runtime: slow start, more memory; the page still needs a new typesetter | Apache-2.0 |

Versions and licenses come from crates.io. GPUI's glyph drawing was read in its source. Maturity and screen reader notes come from project pages and one third-party survey from summer 2026, so they may lag. The notes on GTK, Tauri and Compose are general knowledge, not tested here. No trustworthy numbers for memory or start-up on Linux were found, which is why Stage 1 measures them.

**Outcome:** the same small reader was built in GPUI and in iced. GPUI was chosen; the measurements are under Stage 1.

**Safety net:** the typesetter is a crate of its own that knows nothing about the toolkit. It hands over glyphs and positions. If the toolkit turns out wrong later, the typesetter, the core and the shared logic stay, and only the windows are written again.

## Design

A reading desk under one lamp. The book is the brightest, largest thing; everything else is at the edge of the light.

- **Opens on your book, not on a grid.** The first screen shows the actual passage where you stopped, set as on the page, with the cover beside it. Enter goes on reading. The shelf is below.
- **A real spread.** Two facing pages on a wide window, one on a narrow one. Lines stay at 60 to 70 characters; extra width becomes margin.
- **Margins that work.** Highlights and notes sit in the margin next to their line. There is no permanent sidebar; contents and notes slide in from the edge and leave again.
- **Fine typography.** Justified text with hyphenation and even spacing, hanging punctuation, real small capitals where the font has them. Literata and Atkinson come along from the phone.
- **Keyboard first, mouse complete.** Space, arrows and `j`/`k` to read, `/` to find, `Ctrl+K` to jump to any book, chapter or command. Everything also works by mouse.
- **The phone's themes**, so it is recognizably Recto. The accent marks state only.
- **At home in tiling.** Under niri there is no title bar, and any width from a third of the screen up looks intended. GNOME expects an app to draw its own title bar, so ours is thin, in the paper's color, and hidden where the system does not need it.
- **Calm like Zen Browser**, which the user likes; its layout is not copied. The window is a quiet frame in a shade of the paper, and the book lies in it as one softly rounded sheet. Nothing else shows while reading. Moving the pointer to an edge, or a key, slides a panel over the sheet without moving the text, and it leaves again by itself.
- Motion is one spring without a bounce (`motion.rs`): 200 ms for small things, 300 ms for pages and marks, 420 ms for sidebars and covers. It can be turned around at any moment, the page being read and the charts stay still, and there is none if the system asks for less motion.

## Budgets on this PC

| | Target |
|---|---|
| Cold start to the first screen | under 300 ms |
| Opening a book to its first page | under 150 ms |
| Page turn | no dropped frames at 60 Hz, 3840x2400 |
| Changing text size | under 100 ms |
| Memory while reading | under 200 MB |
| Network | the program never connects to anything; checked by its dependencies and by watching it run |

## Stages

Each stage ends with something to try, and the next one starts when you say so.

### Stage 1: Choose the toolkit

- [x] Typesetter spike (`typeset/`): Parley, one chapter to glyphs, justified and hyphenated
- [x] The same small reader in GPUI: open an EPUB, show a spread, turn pages, change size
- [x] The same in iced
- [x] Measure both under niri: start, memory, page turns, program size, sharpness at scale 2
- [x] Check both for network libraries
- [x] Choose; record the decision in `requirement.md`; delete the loser

#### Results, December 24, 2026

The same reader in both toolkits (the iced one is deleted since), on this laptop (3840x2400 at 60 Hz, scale 2, niri), with *Alice in Wonderland*. Measured with `desktop/measure.sh`, one round.

| | GPUI 0.3 | iced 0.14 |
|---|---|---|
| Start to first frame, 6 starts | 110 to 220 ms | 130 to 140 ms |
| Memory while reading (PSS, without graphics memory) | 65 MB | 64 MB |
| Processor while resting | none | none |
| 400 page turns, one a frame: median, 95%, worst | 16.9, 29.1, 82.9 ms | 16.4, 21.2, 77.2 ms |
| Of those, slower than 25 ms | 26 | 8 |
| Program | 40 MB | 32 MB |
| Crates | 465 | 383 |
| Web client among them | none found, only HTTP types | none found |
| Placing single glyphs | yes | no, words are shaped a second time |
| Italics | exact | gaps after italic words |
| Rust | 1.100 or later | 1.99 works |

- The two start times are each toolkit's own idea of a first frame, so 20 ms between them means nothing.
- Page turns here are far quicker than anyone reads. Laying out a chapter takes 12 to 17 ms and happens between two frames in both readers, which probably explains most slow ones. The real app does it ahead of time, elsewhere.
- The typesetter sets all 1,902 pages of *War and Peace* in 3.1 seconds; its slowest chapter takes 24 ms. No line sticks out, and 14% end in a hyphen.
- GPUI needs Rust 1.100, which `desktop/rust-toolchain.toml` sets for the `desktop` folder alone. These numbers were taken with Rust 1.99 and a workaround that is gone since.
- Not tried yet: input methods, resizing in a tiled column, building for Windows.

### Stage 2: A reader worth reading in

- [x] Full typesetter: headings, lists, quotes, pictures, book styling, stand-in fonts, right-to-left
- [x] Tests that compare laid out pages with saved ones (`typeset/src/saved.txt`)
- [x] Spread and single page, page turns
- [x] Scrolling mode: the same pages as one strip across chapters (`app/src/strip.rs`)
- [x] Keyboard
- [ ] Mouse, wheel and touchpad: clicks, wheel and a touchpad push tried from a script; the feel is for the user to judge
- [x] The place is kept, using the same positions as the phone
- [x] Contents, links, footnotes, going back
- [x] Themes, fonts, size, spacing, line length
- [x] Resizing in a tiled column
- [ ] Typing with an input method (the field supports it since Stage 3; not tried)
- [ ] Building the core for Windows, MuPDF above all

#### Where it stands, December 24, 2026

*Pride and Prejudice* with its pictures, on the same laptop as before, one round of `desktop/measure.sh`:

| | |
|---|---|
| Start to first page, 6 starts | 80 to 170 ms |
| Memory while reading (PSS, without graphics memory) | 90 MB |
| Processor at rest | none |
| 900 frames with a page turn every 15: median, 95%, worst | 16.7, 17.0, 21.9 ms |
| Of those, slower than 25 ms | 0 |
| Program | 44 MB |

- Drawings on white are printed on the paper of light themes. Photographs keep their colors.
- `desktop/try.sh` builds a version that plays keys and clicks, and `desktop/shoot.sh` takes a picture of it. `desktop/check.sh` runs all tests.
- Measure and take pictures only with the screen unlocked: niri hardly draws windows behind the lock screen, and every number comes out far too slow.
- Again with Rust 1.100, one round: start 90 to 110 ms, 95 MB, 0 of 900 frames over 25 ms, worst 24.9 ms.
- Scrolling a screen every quarter second: 0 of 1,200 frames over 25 ms, worst 17.9 ms (*Pride and Prejudice* and *War and Peace*).

### Stage 3: The library

- [x] First screen with the current passage, then the shelf (`app/src/home.rs`)
- [x] Folders: added from a dialog or by dropping, looked through at the start and when the window is come back to. A folder that is not there, such as on an unplugged disk, keeps its books
- [x] Opening from the file manager (`desktop/linux/install.sh`, for one user, no root). PDF and comics are not offered until Stage 5
- [x] Sort, filter, collections, book details
- [x] `Ctrl+K`: books, chapters of the open book, commands, themes (`app/src/finder.rs`)
- [ ] To try by hand: dropping files and folders on the window, the file chooser, typing with an input method

Covers take about 25 ms each to make and titles less than 0.1 ms, so titles are read first and a cover is made when it first comes into view. That puts 3,000 made-up books on the shelf with their titles in about 2.5 seconds. Scrolling through them at full speed while covers were being made: 2 and 10 of 600 frames over 25 ms, worst 33 ms (two rounds, `try` build).

Release build, one round: the desk shows 120 to 160 ms after start with 4 books and 140 to 180 ms with 3,000, using 72 and 101 MB. Reading is as before: 90 to 110 ms, 95 MB, 1 of 900 frames over 25 ms. Scrolling the 3,000: 9 of 600 over 25 ms, worst 34 ms. The program is 47 MB.

### Stage 4: Notes, search and lookup

- [x] Selecting text, highlights and notes in the margin, bookmarks (`app/src/reader/marking.rs`). Where the margin is narrow, a dot stands for the note
- [x] Search in the book and in the whole library, with the core's index filled in the background (`app/src/scholar.rs`)
- [x] Notes page, copy, export to Markdown (`app/src/study.rs`)
- [x] Dictionary and "Who is this?", with the phone's rules: only text before the place counts
- [ ] To try by hand: selecting with a real mouse and touchpad, the file chooser of the export, typing with an input method

Marks are kept as on the phone, with the same ids and colors, so that Stage 6 can sync them. A click on the text no longer turns the page, as text is for selecting now; a click in the margins still does. The dictionary is part of the program and adds 7.5 MB.

Release build, one round: first page 80 to 100 ms after start, 101 MB while reading, nothing used at rest, 1 of 900 frames over 25 ms (26.0). The desk shows after 120 to 150 ms with 75 MB. The program is 55 MB.

### Stage 5: PDF and comics

- [x] Pages, zoom, moving around, two pages side by side (`app/src/reader/pages.rs`, `app/src/plates.rs`). The cover is alone, and so is a wide page
- [x] Selecting, highlights and search in PDF; locked PDF files. The password is asked for once and kept in the library, as on the phone
- [x] Scrolling, always for web comics; manga from right to left, which can be changed for each book
- [ ] To try by hand: pinching on a touchpad, pulling an enlarged page

A fixed page is a chapter with letters that are not drawn (`typeset/src/traced.rs`) over a picture that is, so notes, search and "Who is this?" are the same code as for other books. Pictures are drawn in tiles at the size they are shown (`app/src/tiles.rs`), and a slow drawing stops when nobody looks at it any more. A PDF takes the theme's paper and ink; comics keep their colors.

Keys: `+`, `-` and `0` or Ctrl and the wheel for the size, `w` for the width of the sheet, Space down an enlarged page and on to the next, Ctrl with left and right for the contents.

As on the phone, the place in a book with fixed pages is the page, so a very long page of a web comic opens at its top.

Release build, one round. PDF (65 pages of text): first page 110 to 130 ms after start, 118 MB, 7 of 900 frames over 25 ms while turning pages (worst 30.5). Comic (30 pages of 1400 x 2100): 120 to 140 ms, 121 MB, no frame over 25 ms (worst 21.4). Nothing is used at rest. The program is 55 MB.

### Stage 6: One Recto on phone and PC

- [x] Sync through the shared folder (`app/src/sync.rs`), tried with Recto test on the S21 both ways: place, highlight and note
- [x] Backup and restore, in the phone's format, tried both ways: reading time, theme and goals too
- [x] Reading clock, goals and the Reading page (`app/src/clock.rs`, `app/src/diary.rs`, `app/src/reading.rs`)

Recto syncs when it starts, when its window is come to or left, when a book is closed, when it ends, and once a minute while it is open. If reading went on elsewhere while a book is in view, the page stays and a notice offers to go there.

A place is saved only after reading on. Before, closing Recto saved the open book's place again with a new time, which would have won over a later place from the phone. The book that is made ready at the start no longer counts as opened for the same reason.

A backup carries the theme and the goals between phone and desktop. Sizes and spacings are measured differently, so the desktop's are kept apart in it.

The clock follows the phone's rules, except that two pages side by side may take twice as long before it stops counting. Weeks begin on Monday.

Keys: `r` on the desk for the Reading page; there `g` for goals, left and right for the years.

- [x] Syncthing on the PC and BasicSync 3.35 on the S21, over the local network only: a place read on the PC arrived on the phone. The sync folder was chosen in the file chooser
- [ ] To try by hand: restoring a backup in the file chooser, and a week with Syncthing

Release build, on battery in the power-saving mode: first page 170 to 220 ms after start, and 170 to 210 for the build before this stage, timed in turn 12 times each. 103 MB while reading, nothing used at rest, 2 of 900 frames over 25 ms (worst 26.5). The program is 57 MB. Compare with earlier stages only on mains power.

After Stage 6: every shortcut is in one table (`app/src/keys.rs`) and on one page (`app/src/shortcuts.rs`, `?` or F1), where it can be changed. A key given to something new is taken from what had it in the same place. Only changed keys are saved. Esc can not be changed.

### Stage 7: Every desktop

- [x] Arch package: `desktop/linux/package.sh` makes it from this folder, without going online (`linux/arch/PKGBUILD`)
- [ ] Flatpak for other systems
- [x] A window bar where the desktop leaves it to the app, as GNOME does (`app/src/bar.rs`): moves, resizes and closes the window, with the buttons the desktop is set to. Not on niri, Hyprland, Sway and the like. Seen on niri by saying it is GNOME
- [ ] Tried on KDE and GNOME: title bar, scale, file dialogs, light and dark. Put off by the user on December 25, not a priority
- [ ] Windows: build, installer, fonts, file types; needs a real Windows PC to test
- [x] Keyboard-only use (`app/src/press.rs`): Tab and Shift+Tab go from button to button with a ring around the one that has the keys, Enter and Space press it, any other key goes back to the page. Tab no longer opens the contents or the folders; C still does, and Tab can be given back to them on the shortcuts page
- [x] Contrast: text is at least 4.5 to 1 on the paper and the panels of all twelve themes
- [x] Names for screen readers: every button, switch and field, and the text of the page, which is told anew when it turns. Read back through AT-SPI, the way a screen reader does
- [ ] Heard with a real screen reader (Orca)
- [x] Budgets measured again (December 25, mains power): first page 90 to 100 ms, 106 MB while reading, no work at rest, 3 of 900 frames over 25 ms (1 of 900 before the names and the ring), program 56 MB

### The new design: a desk with a rail (finished December 25)

Asked for by the user: keep the calm, but go beyond the phone's design. The user chose it on December 25.

- [x] A rail at the left (`app/src/rail.rs`): the books being read, at most five and always in the same order, then the shelves, collections and pages. Every row has the same height; a book has a thin ribbon in the color of its cover, its title and how far it is read. One mark glides to where one is. In a book its contents, notes and search stand there instead, and nothing else. Tried before and turned down by the user: small covers ("not looking good") and a pile of colored spines ("heavy and unorganized")
- [x] The rail stays beside the desk and folds away in a book, where the edge or C brings it over the page. Ctrl+B slides it in or out, apart for the desk and for books. Meanwhile a book is only pushed aside, and laid out anew once; other pages flow with it. Under 960 px the rail folds away by itself
- [x] The frame, the panels and the lines take on some of the main color of the cover (`tint` in `app/src/theme.rs`). They stay as bright as before, so contrast is the same; the paper does not change
- [x] The top of the desk has the color of the room, with a larger cover, title and a button to go on; the shelf is a sheet that lies below it
- [x] Notes, Search, Reading and the shortcuts look like the desk (`app/src/page.rs`): the title stands in the color of the room, what it holds lies below on a sheet, and the left edge is the same on all of them. What the rail already leads to is not repeated there
- [x] The panels (text settings, contents, folders, book details, the menu for selected text, Ctrl+K) speak the language of the rail: quiet rows, and a piece of paper under what is chosen. Themes are small round pieces of their paper
- [x] Two books side by side (`Beside` in `app/src/window.rs`): V in a book, Shift+Enter in Ctrl+K, or "Read beside" in the details of a book. Each has its own thread, place, marks and panels; the settings are shared. The keys go to the one with the short line at its top; a click, O or Ctrl+Tab goes to the other. Only the time with that one is counted. Esc closes the book beside. Under 860 px one of them is seen at a time. The same book cannot be opened twice
- [x] One sidebar instead of two drawers, asked for by the user: the left edge brings in the same one that Ctrl+B keeps beside the page, with a button at its top that docks it or lets it go. In a book it has contents, notes and search. Taken from Zen: it can lie over the page, one button at the top, small signs at the foot
- [x] A settings page (`app/src/preferences.rs`, Ctrl+comma): look with a sample page beside it, pages, library with folders, phone and backup, and about. The sidebar and this page share their controls (`app/src/controls.rs`)
- [x] 22 themes, 9 accents that are made readable on each, how much color falls from the cover, and 8 fonts. The six new fonts are cut to Latin, Greek and Cyrillic; none reserves its name
- [x] Notes: passages with the highlighter over them, notes in the margin, covers, a filter by color, and a passage to come back to each day
- [x] Reading: today in large, this week with the goal across it, a square for every day of the year, months and weekdays, and the books in the color of their covers
- [x] The look of the text in a sidebar of its own at the right, asked for by the user, with only what is changed while reading: theme, text, font and page. It can be kept beside the page too. Accent, color from the cover and the rest are on the settings page. Both sidebars are 292 wide
- [x] Notes as on the phone, decided by the user: books with the newest notes first, which fold away, cards tinted like their highlighter, three of each book until the rest is asked for. A plain column, one with large covers and a board of cards were tried first and did not please
- [x] Look with room around everything: themes as discs, one slider below the other, fonts as a list
- [x] Goals are changed in a small card; the reading speed stands beside them, near the top; the most read books stand on a shelf, larger the longer they were read
- [x] Movement (asked for by the user, December 25): a book opens out of its cover and goes back into it (`bloom.rs`), pages, tabs and shelves fade into each other, sidebars slide with the page beside them, one mark glides between choices (`mark.rs`), covers lift toward the pointer, a theme comes over the old one, and the wheel and the touchpad roll on smoothly (`press.rs`). `RECTO_SLOW=8` slows the test build down to look at it.
- [x] Recto test, asked for by the user (December 25): `try.sh` builds an app of its own, with its own name, ID and library (`~/.local/share/recto-test`), so that trying things cannot touch the real one. `linux/install-test.sh` puts it in the launcher, in green
- [x] Books stand on a board, each as tall as its cover
- [x] Measured December 25, release build on mains power: first page 80–110 ms (180 ms the first time), 101 MB after 900 page turns, none of 900 frames over 25 ms, nothing used at rest. A second book adds 2–7 MB
- [x] The user's judgment: finished and merged into `desktop` on December 25
- [x] Measured with the new movement (December 25, while the PC was busy with other work): 0 of 900 frames over 25 ms, 109 MB while reading, no work at rest, program 60 MB. The first page took 210 to 280 ms, the same as the version before it in the same minutes; to be timed again on a quiet PC

### Later, the bigger things

Two books side by side, tabs, editing details and covers in bulk, reading aloud, look backs, importing from other apps, more dictionaries.

## Rules for this branch

- The phone app does not change here. Logic from Kotlin is written again in Rust with tests; the phone moves over to it only after the beta, if at all.
- Changes to `core/` must keep the phone building and its tests passing.
- Everything stays on this PC, as before.

### What the phone had and the desktop did not (December 25)

- [x] Auto-scroll (`P`, the sidebar, Look or `Ctrl+K`), a look for one book, large pictures, cutting off white edges, warm light, a line through the book, time left, focus mode. Keeping the screen on is a setting, off by default.
- [x] Your own fonts; notes and places from KOReader, ReadEra and Moon+ Reader.
- [x] Quote cards, saved as a picture. Copying the picture is not possible, as GPUI only puts text on the clipboard on Linux.
- Reading aloud was built and taken out again, as the user does not need it now (December 25). It is in commit e7eb18f. The sleep timer stays, for auto-scroll.
- [x] A month and a year to look back on, from Reading time, with a picture to save.
- Left out on purpose: volume keys, one-handed taps, brightness edge, turn lock.

### Concluded for now (December 25)

Full-speed version with all of the above, at 2f7eac9, while other programs kept the computer busy: 900 page turns with a median of 16.7 ms and 14 over 25 ms, 110 MB, no work at rest. Opening to the first page took 140-180 ms in one round and 280-360 ms in a busier one; started in turns, the new version took about 330 ms and the one before the new design 360 ms. Time it on a quiet computer before calling the 150 ms target met or missed.

Package: `recto-0.1.0.r100-1`. Merged into `main`. Put off: KDE and GNOME, Flatpak, Windows, a real screen reader.
