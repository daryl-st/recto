# Backup format

"Save a backup" writes one JSON file, in UTF-8. It holds what cannot be found again by looking at the books: reading places, highlights, notes, bookmarks, collections, reading time and settings. Books, covers and imported fonts are not in it.

| Field | Meaning |
|---|---|
| `recto` | Version of this format, now 1 |
| `created` | When it was saved |
| `settings` | Settings of the app, by name |
| `books` | Every book that was opened, finished, marked or put in a collection |

Moments are milliseconds since 1970, in UTC.

Each book:

| Field | Meaning |
|---|---|
| `fingerprint` | The first 16 bytes, in hexadecimal, of the SHA-256 of: the file's size as 8 bytes, lowest first, its first 64 KiB, and the last 64 KiB of what follows them |
| `identifier`, `title`, `author`, `authorSort`, `series`, `seriesIndex`, `format` | As found in the book |
| `chapter`, `offset`, `quote`, `normalizer` | Where reading stopped |
| `progress` | From 0 to 1 |
| `finished` | 1 if it was read to the end or marked as finished |
| `opened`, `moved`, `added` | When it was last opened, last read, and added |
| `style` | How this book looks if not like the others, or empty |
| `collections` | Names of collections |
| `reading` | `day`, counted from 1970 where the reader was, `seconds`, and for the reading speed `words` read steadily in `wordSeconds` of that time, and Chinese and Japanese characters `chars` in `charSeconds` |
| `annotations` | `id`, `chapter`, `start`, `end`, `quote`, `normalizer`, `color`, `note`, `section`, `progress`, `created`, `changed` |

An annotation with the same `start` and `end` is a bookmark. Offsets count UTF-16 code units in the text of the chapter as Recto reads it; `normalizer` is the version of those reading rules. The quote finds the place again if either the file or the rules changed.

An annotation's `id` is the same wherever it is synced to (`docs/sync.md`); `changed` is when it last changed. Backups made before December 15, 2026 have neither.

Restoring adds to the library and deletes nothing. Books are recognized by their fingerprint, so it does not matter whether their files are found before or after. If a book was read in both places, the later reading place wins. An annotation that is already there, by its id or by its text and the moment it was made, is not added again.
