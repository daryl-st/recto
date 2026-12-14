# Stage 5 measurements

December 14, 2026. Benchmark build on a Galaxy S21 Ultra (Android 15). A fast phone: the low-end budgets remain unproven.

## What was added

- **Lookup.** Holding a word shows its first meaning above the highlight colors. Touching that shows every meaning, with examples and words that mean the same, which lead to their own meanings.
- **Footnotes.** Touching the mark of a note shows the note over the page. "Go to note" goes there.
- **Pictures.** One tap on a picture, or two fingers moving apart, shows it on the whole screen, up to eight times enlarged.
- **Links.** After following one, a button and the back gesture lead back, until two more pages have been turned.

## Dictionary

Open English WordNet 2026+, with about 250 short entries of our own for words it leaves out: pronouns, prepositions, conjunctions, contractions and old forms such as "hath". It has 156,427 words and 120,923 meanings. The file is read in place inside the app, one small block at a time.

| | Budget | Measured |
|---|---|---|
| Lookup, 30 words on the phone | 100 ms | 1.7 ms median, 5.1 ms at worst |

Words of real books that it knows, counted before contractions were added:

| Book | Of all words on the page | Of all different words |
|---|---|---|
| Sherlock Holmes | 98.8% | 96.0% |
| Pride and Prejudice | 98.1% | 97.2% |
| The Brothers Karamazov | 95.9% | 94.6% |
| Ulysses | 94.1% | 76.2% |

Most of the rest are names of characters.

Sizes of the alternatives: the same dictionary without names takes 6.5 MB instead of 7.5 MB. Princeton WordNet 3.1 is a download of 16 MB, GCIDE one of 14 MB, and the raw data of the English Wiktionary is 3.4 GB.

## Budgets

| Metric | Budget | Stage 4 | Now |
|---|---|---|---|
| Cold start until the books are visible | 300 ms | 169 ms | 172 ms |
| Tap to first page, EPUB | 150 ms | 47 ms | 44 ms |
| Memory while reading, EPUB | 150 MB | 101 MB | 97 MB |
| Memory with a picture enlarged | 150 MB | | 126 MB |
| APK, two ABIs | none | 24.3 MB | 32.0 MB |
| APK, arm64 only | none | about 14 MB | 21.5 MB |

Parts of the arm64 APK: the core 9.8 MB, the dictionary 7.5 MB, Kotlin code 2.8 MB, fonts 1.1 MB, the rest 0.3 MB. A store that compresses downloads would send about 17 MB.

## Checks

69 unit and 6 integration tests of the core, and 42 tests on the phone, all pass. The merged manifest does not ask for INTERNET. Footnotes were also checked against every link in 67 test books; chapter numbers in capitals and links back from notes are not mistaken for notes.

A real comic, "The Yellow Kid" volume 1, arrived after these measurements: a compressed RAR 5 archive of 32 MB with 68 pages. It opens in 14 ms on the PC, every page unpacks exactly as it does with libarchive, and 200 rounds of random damage cause no crash. It was not opened on the phone yet.

## Not done yet

- Opening a picture with two fingers was not tried by script, as `adb` has no second finger
- Looking up words in a PDF, and all of this in scroll mode, were not tried by hand on the phone
- Dictionaries for other languages, and StarDict files
- Measurements on a low-end phone
