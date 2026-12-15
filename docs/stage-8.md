# Stage 8: accessibility, low memory and storage, crash resilience

Steps 1 to 3, started December 15. Tried on the Galaxy S21 Ultra in Recto test.
The store listing waits; the user runs the beta.

## 1. Accessibility

- Contrast: every text color passes AA (4.5:1) in Paper, Sepia, Dusk and Night,
  the lowest being muted on surface in Paper at 4.56. Text on highlights is at
  least 5.37:1. The switch was the one failure: off, it was a track in the line
  color, 1.2 to 1.65:1 against the sheet. Off is now an outline with a dark
  knob in the muted color, about 4.5:1.
- Selecting text with a screen reader: every page, reflowed or PDF, has a
  "Select text" action. It opens a list of the sentences on the page and the
  highlights already there; choosing one selects it and brings the usual menu
  (highlight colors, note, copy, look up, share, remove). `ui/ChooseText.kt`.
- Large text: rows that had a fixed height (lists of notes, search results,
  the Reading page, removable folders, choices, switches, the reader's top bar)
  now have a minimum height and grow with the text.
- Not yet tried: TalkBack itself and the largest system font size, which change
  settings for the whole phone. The user can try them by hand.

## 2. Low memory and low storage

- `onTrimMemory`: while Recto is in use, half of the cover cache and of the
  open book's picture cache are freed (all the covers while reading); in the
  background, all of them. Pictures on screen stay.
  Measured with a PDF open: 141 MB, 129 MB after `RUNNING_CRITICAL`, 52 MB after
  `BACKGROUND`.
- A full disk: the core test `survives_a_full_disk` caps the database's size.
  Writes fail with an error, what was saved stays, the file passes
  `integrity_check`, and all works again once there is room.
- When a place or a library change cannot be saved, Recto says
  "Recto can't save to your library. Your phone may be out of space." A saved
  password that cannot be kept is asked for again next time.

## 3. Crash resilience

- Android may stop Recto in the background. A book that was open opens again,
  on the same page (checked with `am kill`: page 227 before and after).
- A crash in Kotlin code is written to `files/last-crash.txt`; crashes in
  native code and freezes come from Android's record of how the app exited
  (Android 11 and later). The next start says "Recto closed unexpectedly last
  time." with "Share report", which opens the share sheet. Nothing leaves the
  phone unless the reader shares it. Checked with `am crash`.
- Books cannot loop a crash at startup: Recto never opens a book by itself on
  starting, only when Android restores it.
- `damage`: 28 demo books, 200 damaged copies each; none panicked. The tool
  itself stopped on an empty file and now opens it once instead.

## Checks

- `cargo test`: 95 + 6 pass; clippy clean.
- App tests on the phone: 71 of 71.
