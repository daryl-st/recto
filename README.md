# Recto

A fast, calm reading app for Android that works entirely offline. No ads, no accounts, no trackers, and no network permission at all.

Recto is in development and not released yet.

## What it reads

EPUB, MOBI, AZW3, FB2, TXT, Markdown, PDF, and comics (CBZ and CBR).

## What it does

- **Reading:** pages or scrolling, warm light and dark themes, your own fonts, justified text, and a look for each book. One-handed taps, volume keys, and brightness along the edge of the screen.
- **Library:** your folders scanned in the background, collections, covers, and books opened from other apps.
- **Notes:** highlights in several colors, notes and bookmarks, all exported as Markdown.
- **Search:** across a whole book, or every book in the library at once.
- **Lookup:** a built-in English dictionary, with footnotes shown where you read them.
- **Reading aloud:** uses the phone's own voices, with a sleep timer.
- **Your reading:** time, speed, and goals for each day, week, month or year.
- **Portability:** full backup and restore, sync through a folder you already sync, and importers for KOReader, ReadEra and Moon+ Reader.
- **Locked PDFs:** opened with their password.

Everything stays on the phone. Sync works by writing a file into a folder you choose; moving that folder between devices is up to the sync tool you already use.

## How it is built

| Path | Contents |
|---|---|
| `core/` | Rust: format parsers, one document model for every reflowable format, storage (SQLite), and search (FTS5) |
| `ffi/` | A thin [UniFFI](https://mozilla.github.io/uniffi-rs/) bridge between the core and Kotlin |
| `android/` | The Android app, in Kotlin and Jetpack Compose. Pages are laid out with the platform's text engine |
| `docs/` | Measurements and notes for each build stage, plus the backup and sync formats |
| `tools/` | Scripts for measuring speed and for making test libraries |

The product, architecture and build plan are in [requirement.md](requirement.md). The backup format is described in [docs/backup.md](docs/backup.md), and sync in [docs/sync.md](docs/sync.md).

## Building

You need:

- Rust (stable), with the Android targets: `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`
- [cargo-ndk](https://github.com/bbqsrc/cargo-ndk)
- The Android SDK with NDK 28.2.13676358, and JDK 17

```sh
cargo test                                 # the core's tests
cd android && ./gradlew :app:assembleDebug # the app; builds the Rust core too
```

Android 10 (API 29) or later is required.

`./gradlew :app:assembleRelease` makes the APKs that are handed out: one for 64-bit ARM phones (`arm64-v8a`, most of them), one for phones with a 32-bit Android (`armeabi-v7a`, many cheaper ones), one for x86_64, and a universal one that holds all three and fits any of them, in `android/app/build/outputs/apk/release/`. They are signed with the key named in `~/.config/recto/release.properties` (`storeFile`, `storePassword`, `keyAlias`, `keyPassword`), or in the file given with `-PreleaseKey=<file>`. Without one, the APKs come out unsigned. Every update must be signed with the same key, or Android will not install it over the last one.

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE).

- PDF files are drawn by [MuPDF](https://mupdf.com), also under the AGPL.
- The bundled fonts, Literata and Atkinson Hyperlegible, are under the SIL Open Font License; their license texts are in `android/app/src/main/assets/fonts/`.
- Definitions come from [Open English WordNet](https://en-word.net), under CC BY 4.0, which is derived from Princeton WordNet; see `android/app/src/main/assets/dictionary/LICENSE.txt`.
