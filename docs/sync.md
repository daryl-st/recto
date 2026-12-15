# Sync format

Recto keeps reading places, finished marks and annotations the same on several devices without a server. You choose a folder that another app, such as Syncthing, already keeps the same on each device. Each Recto writes one file there, `recto-<device id>.json`, and only ever reads the others. No file is changed on two devices at once, so sync apps never make conflict copies of it. If one makes a copy anyway, Recto reads it like any other file. Recto itself never goes online.

Each file holds everything its device knows, not only what changed. So reading the same file twice, or files in any order, gives the same result. A device that missed one file still gets the changes it held from another device's file.

When it happens: when Recto starts or comes back to the front, it reads the files that changed since it last looked, then writes its own if the library changed. It also writes when a book is closed and when the app goes to the background.

The file is UTF-8 JSON. Times are milliseconds since 1970, in UTC.

| Field | Meaning |
|---|---|
| `rectoSync` | Version of this format, now 1 |
| `device` | The device's own id, random, 32 hexadecimal digits |
| `name` | What the device is called, for people |
| `written` | When the file was written |
| `books` | Every book that was read, marked finished or annotated, with annotations removed |

Each book:

| Field | Meaning |
|---|---|
| `fingerprint` | As in the backup format (`docs/backup.md`): the same file has the same fingerprint everywhere |
| `identifier`, `title`, `author`, `authorSort`, `series`, `seriesIndex`, `format` | As found in the book |
| `chapter`, `offset`, `quote`, `normalizer`, `progress` | Where reading stopped |
| `moved` | When the place last moved |
| `opened`, `added` | When it was last opened, and added |
| `finished`, `finishedAt` | 1 if finished, and when that last changed |
| `annotations` | `id`, `chapter`, `start`, `end`, `quote`, `normalizer`, `color`, `note`, `section`, `progress`, `created`, `changed` |
| `removed` | `id` and `at`: annotations removed on some device, and when |

An annotation's `id` is the same on every device. An annotation with the same `start` and `end` is a bookmark. Offsets and the quote work as in the backup format.

Merging, what changed last wins:

- The reading place comes from the file whose `moved` is later.
- `finished` comes from the file whose `finishedAt` is later.
- An annotation comes from the file whose `changed` is later.
- A removed annotation stays removed unless it changed after it was removed. Removals are kept, so a device that has not heard of one yet cannot bring the annotation back.
- A book that is only known from another device is kept until its file turns up here, as with a restored backup.

Not synced: settings, the look of each book, collections and reading time. They differ between devices on purpose or would be counted twice. A backup carries them.
