# Comparison with other reading apps

December 14, 2026. Galaxy S21 Ultra (Android 15), all apps on the same phone within half an hour. Every app was stopped first, then opened the same EPUB directly. Times are read from screen recordings, from the first change on screen until the page is visible.

| | Recto | ReadEra 26.12.04 | Librera 10.2.31 | KOReader 2026.07.1 |
|---|---|---|---|---|
| Complete Works of Shakespeare, first time (one run) | 0.2 s | 4.0 s | 4.1 s | 2.5 s |
| The Brothers Karamazov, opened before (median of three) | 0.25 s | 1.3 s | 0.2 s | 1.0 s |
| Memory after ten page turns | 77 MB | 278 MB | 367 MB | 136 MB |
| Size | 21.5 MB, arm64 | 18.8 MB as installed | 128.7 MB, four ABIs | 30.1 MB, arm64 |
| Asks for internet access | No | Yes | Yes | Yes |
| Asks for access to all files | No | Yes | Yes | Yes |
| Meaning of a word, as installed | On the page | Has a dictionary button, not tried | Leads to the web or other apps | Dictionaries must be added first |

Notes:

- Librera keeps prepared pages of books it has opened, which makes it slightly faster than Recto the second time. One of its three runs took 1.1 s.
- ReadEra is smaller than Recto. Without the dictionary Recto would be 14 MB.
- ReadEra ran with the settings already on the phone, the others as installed.
- Features the others have and Recto does not yet: reading aloud, translating through other apps, and sharing a passage. KOReader also has Wikipedia and a vocabulary trainer, both of which need the network or more setup.
- Not compared yet: PDF, comics, page turning and large libraries.
