# Recto: Product, Architecture and Build Plan

Draft v0.2. App name: Recto. Written December 9, 2026; amended December 12, 2026 (see Section 14).

## 1. Purpose of this document

This document defines what we are building, why it should win users from the incumbent reading apps, how it is put together, and in what order we build it so that complexity never outruns the value delivered. It is deliberately opinionated, but every major fork in the road is marked as a numbered decision (D1, D2, and so on) in Section 11. All of them are now decided. Reopening one gets a conversation first, and this document is updated afterwards.

## 2. Product vision

A reading app for people who just want to read. It opens instantly, works entirely offline, handles whatever file you throw at it, and gets out of the way. It has no ads, no accounts, no trackers, no cloud dependency, and no feature that exists only to fill a marketing list. The goal is that someone installs it, opens a book they were halfway through in another app, and within a minute feels that the old app was slower, noisier, and more cluttered than they had realized.

The positioning is not "more features than everyone". It is "every feature a serious reader expects, executed with better speed, polish, and respect for the user's data than anything else". The incumbents we are measured against are Moon+ Reader, ReadEra, and KOReader. Stage 0 includes a structured teardown of all three, so claims about their weaknesses become measured numbers rather than impressions.

## 3. Principles

The principles below are the guardrails that keep the app lean. When a proposed feature conflicts with one, the principle wins unless we consciously amend it.

**Speed is the feature.** Performance budgets (Section 9) are release gates, not aspirations. A feature that breaks a budget does not ship until it is fixed or cut.

**Offline is total.** The app requests no network permission at all in its first releases. Anything that would need the network (sync, online dictionaries, metadata lookup) is either replaced by a local equivalent or left out.

**The user owns their data.** Books are read in place from where they already live. Annotations, positions, and settings are stored in open, documented formats and can be exported at any time. Leaving the app should be easy, which paradoxically is what makes people stay.

**One document model.** Every file format is converted by an adapter into a single internal representation. Everything downstream (layout, search, annotations, rendering) is written once. This is the single most important rule for keeping complexity flat as formats are added.

**Few settings, good defaults.** A small, well-designed set of visible options, with deeper controls layered behind an "advanced" screen. We measure success by how rarely a new user needs to open settings.

**No plugin system, no scripting, no theming engine.** These are where lean apps become bloated apps. If a capability is worth having, it goes into the core, designed properly.

## 4. Target users and core scenarios

The primary user reads novels, nonfiction, and long-form documents on a phone, often in short sessions throughout the day and long ones at night. They may have hundreds of books accumulated from different sources, in several formats, sitting in ordinary folders. They care about night-time comfort, quick lookups, and never losing their place. A secondary user reads technical PDFs and comics, and a power user wants deep typographic control and portable annotations.

The core scenarios that must feel flawless are: opening a book and landing on the exact line where they stopped; changing font size or margins without losing position or waiting; searching for a word and jumping to it instantly; looking up an unfamiliar word without leaving the page; highlighting a passage and finding it again later; and switching from another reading app without losing history.

## 5. Scope

### In scope

Formats: EPUB, TXT, Markdown, FB2, CBZ and CBR, PDF, MOBI and AZW3 (DRM-free only), and later possibly DJVU. Reading modes: paged and continuous scroll. Library: folder-based, no import step. Annotations: bookmarks, highlights, notes, with Markdown export. Search: in-book and library-wide, fully offline. Dictionary: offline, using locally installed dictionary files. Typography: fonts, size, spacing, margins, justification, hyphenation, themes including a true dark mode. Utilities: text-to-speech using the system engine, auto-scroll, tap zones and volume keys, brightness gesture, backup and restore, and importers from other reading apps where feasible.

### Out of scope, at least for now

Machine learning and on-device models of any kind. Accounts, cloud services, and social features. A store or catalog. DRM handling. Ads and analytics. Plugin or scripting support. Any feature that requires a network connection.

## 6. Feature set by area

The baseline every switcher will check in the first five minutes is listed here, grouped by area, together with the differentiating behavior we want in each.

**Opening and navigation.** Table of contents, chapter jumps, a progress scrubber with chapter markers, back-navigation after following a link or footnote, and "continue reading" as the first thing on the home screen. Differentiator: reopening restores the exact character offset, and a book opens to its first page in well under the performance budget regardless of size.

**Typography and appearance.** Font family and size, line height, paragraph spacing, margins, alignment, hyphenation, custom font import, and a small set of excellent themes (light, sepia, dark, true black). Per-book overrides. Differentiator: changes apply live with no visible re-pagination delay and no loss of position, because positions are stored as offsets in the document, never as page numbers.

**Reading controls.** Tap zones, swipe and slide page turns, vertical scroll mode, volume-key page turns, brightness gesture along a screen edge, orientation lock, and auto-scroll. Differentiator: page turns animate at the display refresh rate without dropped frames, using pre-rendered neighboring pages.

**Library.** Folder watching, covers and metadata from the files themselves, series and author grouping, collections, sorting, and filtering by format and status. Differentiator: files are read where they are, nothing is copied, and the library appears populated within seconds of first launch.

**Annotations.** Bookmarks, highlights in several colors, notes, and an annotations browser per book and across the library. Differentiator: everything is exportable to Markdown with exact locations, and stored in an open format so it survives leaving the app.

**Search and lookup.** In-book search with context snippets, library-wide full-text search, and tap-to-define using offline dictionaries. Differentiator: search works on a freshly added book before indexing finishes, and results appear as you type.

**Utilities.** Text-to-speech through the system engine with sentence highlighting, reading statistics kept locally and presented quietly, backup and restore to a single file, and importers for other apps' positions and annotations where their data is accessible.

## 7. Architecture

### 7.1 Overview

The system has three layers. A Rust core owns everything that is computation-heavy or must be correct: format adapters, the document model, indexing, and storage. A layout and rendering layer turns the document model into pages. A thin UI shell handles screens, gestures, and platform integration. The boundary between the core and the shell is a small, explicit API, so either side can be tested and profiled independently.

### 7.2 The document model

Every adapter produces the same structure: a tree of blocks (paragraph, heading, list, image, simple table, block quote, footnote body, page break) containing inline runs (text with style flags, links, footnote references, inline images, and ruby annotations for CJK). Positions in a document are expressed as a stable locator: a chapter identifier plus a character offset within the chapter's normalized text, counted in UTF-16 code units. Each saved locator also carries the normalizer version that produced it and a short quote of the surrounding text, so a position can be re-anchored if a later parser fix changes the normalized text. This locator is the currency of the whole app. Reading position, bookmarks, highlights, search hits, and sync data all use it, which is why font changes and re-layout never invalidate anything.

Fixed-layout formats (PDF, comics) do not fit this model, and we do not pretend they do. They get a parallel page-based path with their own locator (page number plus optional rectangle), sharing the library, annotation storage, and UI chrome but not the layout engine.

### 7.3 Format adapters

EPUB is a zip of XHTML, CSS, and metadata. The adapter streams entries from the archive on demand rather than unpacking, parses the spine and table of contents, and converts content to the document model while honoring a defined subset of CSS (Decision D7). FB2 is XML and straightforward. TXT and Markdown are trivial but need encoding detection. MOBI and AZW3 are parsed into the same model for DRM-free files. CBZ and CBR are image archives handled by the page-based path. PDF is rendered by a library (Decision D6), with an optional text-extraction reflow mode as a best-effort feature later.

### 7.4 Layout and pagination

Layout is where reading apps win or lose. The strategy is to hide cost rather than eliminate it. When a book opens, only a small run of blocks around the reading position is laid out, so the first page appears immediately even when a chapter is very large (many TXT files are one single chapter). The remaining text is paginated on a background thread. Results are cached, keyed by book, layout settings, and viewport size, so reopening a book with unchanged settings costs nothing. Until background pagination completes, total page count and percentage are estimated from character counts, and they refine silently as real numbers arrive.

Where layout physically runs was decided in D3: the platform text engine, which provides correct shaping, bidirectional text, and hyphenation, behind a clean interface so the layout stage can be replaced by a Rust implementation if profiling demands it.

### 7.5 Rendering

Each page is rendered into a cached bitmap or display list. The current page and its two neighbors are always prepared, so a page turn is an animation of already-rendered surfaces rather than live layout. Scroll mode uses the same machinery with tiles instead of pages. Image decoding happens off the main thread and respects memory limits, with downscaling to screen resolution. Selection, highlight drawing, and hit-testing are driven by the layout output, not by re-parsing the text.

### 7.6 Storage

A SQLite database holds the library index, reading positions, annotations, and settings. Full-text search uses FTS5 with one index for all books, filtered by book for in-book search, built lazily in the background. It lives in a separate database file that can be deleted and rebuilt, so backups stay small. Tokenization needs care for Chinese, Japanese, and Korean text, where whitespace tokenizers fail (Decision D8). Annotations are additionally exportable to Markdown and to a documented JSON sidecar format, so the data is never trapped.

### 7.7 File access

On Android, reading arbitrary folders in place is constrained by scoped storage. The realistic options are Storage Access Framework tree grants, which are safe and policy-compliant but have slower per-file access and require careful caching, or broad all-files access, which is fast and simple but restricted by store policy and unsettling to users. This is a first-order decision (D4) because it affects library scanning speed, distribution options, and the first-run experience.

### 7.8 Threads and responsiveness

The UI thread does nothing but input handling and drawing prepared surfaces. Parsing, layout, pagination, indexing, and image decoding run on worker threads with priorities: whatever the user is looking at always preempts background work. Indexing and pagination are cancellable and resumable, so closing a book or backgrounding the app never leaves corrupt state.

## 8. Technology stack

The stack below reflects decisions D1 to D8. Entries without a decision number remain open for discussion.

| Layer | Choice | Alternative considered | Notes |
|---|---|---|---|
| Core language | Rust | Kotlin/C++ | Memory safety, speed, and one core reusable on other platforms |
| Android UI | Kotlin with Jetpack Compose (D2) | Flutter | Reading page is a custom-drawn surface; Baseline Profiles and R8 from day one |
| Desktop UI | Separate shell in Rust with GPUI (D12) | iced, Slint, Compose Multiplatform | Shares the Rust core, not UI code; own text layout in `desktop/typeset` |
| Core/UI bridge | UniFFI | JNI | Coarse, handle-based API to keep boundary cost low |
| Storage and search | SQLite with FTS5 (rusqlite) | tantivy for search | One file, simple backup, good enough for our scale |
| ZIP and XML | zip, quick-xml or roxmltree | n/a | Streaming access to archive entries |
| HTML and CSS subset | html5ever plus a small CSS subset engine of our own (D7) | Full CSS engine | Lean subset with publisher/default styling toggle |
| Text layout | Platform text engine on Android (D3) | cosmic-text | Behind a layout interface |
| File access | Storage Access Framework (D4) | All-files access | File descriptors handed to the Rust core |
| PDF | MuPDF (D6) | pdfium | AGPL licensing, see D5 |
| MOBI and AZW3 | libmobi | Own parser | LGPL; evaluated in Stage 4 |
| CBR | libarchive | UnRAR | UnRAR's license is not AGPL-compatible; evaluated in Stage 4 |
| App structure | ViewModel and StateFlow | Hilt, Koin | No dependency injection framework |
| Dictionaries | English, inside the app (Open English WordNet 2026+) | StarDict files, Wiktionary extracts | Works at once and offline. Other dictionaries come later; see Section 14 |
| TTS | Android system engine | Bundled engine | Offline voices depend on what the user has installed |
| Testing | cargo tests, golden-file layout tests per platform, benchmark suite in CI | n/a | Budgets enforced automatically |

Two supporting practices are non-negotiable. First, a corpus of test books (clean EPUBs, malformed ones, huge ones, right-to-left, CJK, image-heavy, scanned PDFs) used by automated tests from Stage 1 onward. Second, a benchmark harness that records cold start, time to first page, page-turn frame time, search latency, memory, and battery drain on a designated low-end device, run on every significant change.

## 9. Performance budgets

These are initial targets, to be recalibrated after the Stage 0 teardown measures the incumbents and our chosen test device.

| Metric | Target |
|---|---|
| Cold start to library visible | under 300 ms |
| Tap on book to first page visible | under 150 ms (cached) and under 400 ms (first open) |
| Page turn | no dropped frames at the display's refresh rate |
| Font size change on a long book | visible reflow under 100 ms for the current view |
| In-book search, typing to results | under 100 ms on a 1,000-page book once indexed |
| Memory while reading | under 150 MB for typical books |
| Idle battery impact | negligible; no background work when the app is closed |

## 10. Incremental build plan

The plan is built so that every stage produces something usable, each stage reuses the previous stage's foundations without rewriting them, and the complexity added at each step is bounded and named. Every stage ends with exit criteria that include the performance budgets.

### Stage 0: Foundations and measurement

Goal: replace assumptions with numbers. Build a spike that exercises the whole path: open a file through the Storage Access Framework, parse it in Rust, cross the UniFFI bridge, lay out and render in Kotlin with Compose (library grid, shared-element transition into the reader, swipe page turn). Measure cold start, first page and page turns on the designated low-end device. In parallel, install and benchmark Moon+ Reader, ReadEra, and KOReader on the same books, recording cold start, first page, page-turn smoothness, search latency, and taps required for common tasks. Investigate whether the incumbents' backup or database formats can be read for later migration. Exit criteria: a written teardown, a benchmark baseline, the D2 spike result (page-turn and cold-start budgets met on the test device), and the exact test device chosen.

### Stage 1: The simplest honest reader

Goal: open one file and read it beautifully. EPUB and TXT only. Open from the system file picker, paged and scroll modes, exact-position restore, basic typography (font, size, spacing, margins), light, dark, and sepia themes, table of contents. No library yet. The reading surface exposes its text to screen readers from this stage. Complexity added: the document model, one adapter family, layout and render pipeline, and minimal position storage. Exit criteria: all performance budgets for single-book reading met on the test device. This stage proves the architecture; if it feels slow here, we fix it before adding anything.

### Stage 2: Library

Goal: make it a place you live in. Folder selection, background scanning, covers and metadata, continue reading, sorting, collections, and format and status filters. Complexity added: file access layer and the library database. Exit criteria: a library of several thousand files scans without blocking the UI, and the library appears populated within seconds on first launch.

### Stage 3: Annotations and search

Goal: make the book interactive and findable. Bookmarks, highlights, and notes with an annotations browser; in-book search; library-wide full-text search with lazy indexing; Markdown export. Complexity added: selection and hit-testing, FTS indices. Exit criteria: search works immediately on a new book and improves as indexing completes; annotations survive font and layout changes.

### Stage 4: More formats

Goal: handle the files people actually have. FB2, Markdown polish, CBZ and CBR with a dedicated comic mode, PDF rendering with page-based navigation, and MOBI and AZW3 for DRM-free files. Complexity added: each format is an adapter, plus the parallel page-based path for fixed layout. The document model does not change. Exit criteria: the test corpus opens correctly, malformed files fail gracefully, and no format regresses the budgets of the others.

### Stage 5: Lookup and in-text interaction

Goal: never leave the page. Offline dictionary lookup from local files, footnote popups, image zoom, link back-navigation, and a refined selection menu. Complexity added: dictionary store and a lookup UI. Exit criteria: tap-to-define returns in under 100 ms for installed dictionaries.

### Stage 6: Parity and polish

Goal: remove every excuse to go back. Tap-zone configuration, volume keys, brightness gesture, auto-scroll, system text-to-speech with sentence highlighting, custom font import, per-book settings, hyphenation, reading statistics, and backup and restore. Complexity added: many small features, each guarded by the principle that defaults must be good and settings few. Exit criteria: a feature-parity checklist against the incumbents, built from the Stage 0 teardown, is fully checked.

### Stage 7: Switching and portability

Goal: make migration painless and data permanently portable. Importers for reading positions and annotations from other apps where their data is reachable, file-based sync through whatever the user already uses (a synced folder), and a documented annotation format. Complexity added: importers and the sync layer, both optional and isolated. Exit criteria: a user can move from another app with their history intact in a few taps, and move out just as easily.

### Stage 8: Hardening and release

Goal: ship with confidence. Accessibility pass (screen reader support, large text, contrast), low-memory and low-storage behavior, crash resilience, a store listing that leads with the numbers we measured, and a beta with real readers. Sustainability (D10) is revisited after the beta.

### Complexity guardrails across all stages

New formats never change the document model. New features never add a setting without removing or hiding another. Background work must be cancellable. Every stage's budgets are re-run before the next begins, so a regression is caught within one stage of when it was introduced. Anything that requires the network, an account, or ML is rejected by default and requires an explicit amendment to this document.

## 11. Open decisions for discussion

All decisions are made. Each item lists the question and the decision.

**D1. Platform scope. Decided: Android first.** Desktop follows later as a separate UI shell on the same Rust core, which stays platform-neutral so other shells remain possible.

**D2. UI toolkit. Decided: Kotlin with Jetpack Compose.** Compose draws the library, settings, and navigation; the reading page itself is a custom-drawn surface fed by pre-rendered pages. Baseline Profiles and R8 are required from the first build to meet the cold-start budget. The Stage 0 spike (library grid, shared-element transition into the reader, swipe page turn at full refresh rate on the test device) validates the choice, and D2 reopens only if it misses the page-turn or cold-start budget.

**D3. Where layout runs. Decided: the platform text engine behind a layout interface.** On Android that means StaticLayout and PrecomputedText, which provide shaping, bidirectional text, and hyphenation and can run on background threads. The interface leaves room to swap in a Rust layout later. Consequences: the pagination cache is keyed by device and OS version, golden-file layout tests are per platform, and the minimum SDK (D11) is chosen with text-engine features in mind.

**D4. File access model on Android. Decided: Storage Access Framework for now.** Implementation notes: persist tree URI grants; list folders with batched DocumentsContract queries rather than DocumentFile; hand file descriptors to the Rust core so archives stream without copying; cache metadata in SQLite; rescan at launch and on demand, since change notifications are unreliable. On Android 11 and later the folder picker cannot grant the Downloads folder or the storage root, so first run must explain this, offer picking individual files, and accept books opened from other apps. Revisit if library scan time misses the Stage 2 exit criteria.

**D5. Licensing and distribution. Decided: AGPL-3.0-or-later, on Google Play and F-Droid.** MuPDF (D6) is AGPL-licensed, and this is the straightforward match. All dependencies must be AGPL-compatible (MIT, BSD, Apache-2.0, and MPL are), contributions arrive under the same license, and a closed or differently licensed edition would need a commercial MuPDF license from Artifex.

**D6. PDF engine. Decided: MuPDF**, through Rust bindings and behind its own adapter. Its text extraction also supports PDF search and the later reflow mode. PDF is the largest native-size contributor, so APK size per ABI is measured from the first integration.

**D7. CSS fidelity for EPUB. Decided: lean.** A defined subset covering typography, alignment, spacing, image floats, and basic tables, with a toggle between publisher styling and our defaults. The platform text engine has no general support for floats, tables or ruby text, so these need custom layout work; until it exists they degrade to plain blocks. Anything else is ignored by design, and additions need a concrete case from the test corpus.

**D8. Tokenization for search. Decided: English and similar space-delimited languages first.** The default FTS5 tokenizer with diacritic folding, prefix indexes for search-as-you-type, and no stemming in the first release. Tokenization sits behind an interface, and each index records its tokenizer version, so adding CJK support later (bigram splitting) means a background re-index, not a redesign.

**D9. Data portability and sync format. Decided: one file per device in a synced folder.** The reader picks a folder that a file-sync tool they already run keeps the same on each device. Each device writes only its own file, holding all it knows, and reads everyone else's, so the sync tool never sees one file changed in two places. Every annotation has an id of its own and the moment it last changed, removed ones leave their id behind, and what changed last wins. The format is the backup format with these additions, documented in `docs/sync.md`. Sidecar files next to each book were considered and left out: they need write access to book folders and can conflict.

**D10. What "free" means for sustainability. Decided: free to use is a promise.** The app stays fully free and unrestricted, with no ads. How the project sustains itself is revisited after the beta.

**D11. Test device and minimum supported hardware. Decided: minimum Android 10 (API 29), benchmarked on an older low-end phone.** The benchmark phone has about 3 to 4 GB of RAM and a 60 Hz screen, where the frame budget is 16.7 ms, and every budget in Section 9 must hold on it. Newer features (blur, shaders, predictive back, better line breaking) are progressive enhancements. The exact device is chosen in Stage 0, and the floor is revisited if measurements demand it.

**D12. Desktop toolkit. Decided: GPUI.** The same small reader was built in GPUI and iced and measured on the user's laptop. Start-up and memory were alike; GPUI places every glyph where our own typesetter puts it, while iced shapes words again and leaves gaps after italics. GPUI is young and changes often, so the typesetter is a crate that knows nothing about it, and D3's layout interface holds on the desktop too.

## 12. Risks

Pagination and layout correctness across messy real-world EPUBs is the largest technical risk, mitigated by the test corpus and the layout seam in D3. Android file access policy could change what is distributable, mitigated by resolving D4 early. The incumbents may be better than assumed, mitigated by measuring them in Stage 0 rather than trusting impressions. Scope creep is the largest non-technical risk, mitigated by the guardrails in Section 10 and by treating the out-of-scope list as binding. Book files are untrusted input: the parsers enforce size and depth limits, are fuzzed, and native dependencies are kept current.

## 13. Suggested discussion order

D1 to D8, D10, and D11 are decided. Stage 0 starts with the Compose spike and the competitor teardown. D9 (data portability and sync) can wait until the middle of the build, but its data-model rules (book identity from the content hash together with the file's own identifier and metadata, so editing metadata does not orphan annotations; per-entry UUIDs and timestamps) should be applied from Stage 1.

## 14. Amendments

**December 12, 2026 (v0.2).** Named the app Recto. Target is ordinary phones; e-ink devices are not a target. Confirmed AGPL-3.0-or-later and distribution on Google Play and F-Droid. Strengthened saved positions, switched to layout in small runs, merged the search indexes into one rebuildable file, widened the Stage 0 spike, removed WebDAV because it needs the network permission, and recorded the folder picker limits. The interface should feel clean, warm, fast and smooth.

**December 13, 2026.** Stage 1 built. Book styling uses our own small CSS engine instead of a library. Layout and reader tests run on a connected phone, because they need Android's real text engine. Results are in `docs/stage-1.md`. The low-end phone and the competitor teardown are still outstanding.

**December 13, 2026.** Stage 2 built. Books are stored apart from the files they are found in, so copies are one book and a moved file keeps its place. Scanning 3,000 books through the Storage Access Framework lists them in 2 seconds, so D4 stands. Results are in `docs/stage-2.md`.

**December 13, 2026.** Stage 3 built. The search index only says which chapters contain the words; exact places come from the text, so unindexed books are searched the same way. Chinese, Japanese and similar text is indexed as pairs of characters from the start, ahead of D8. Looking something up does not move the saved reading place until a page is turned. Results are in `docs/stage-3.md`.

**December 14, 2026.** Stage 4 formats added. FB2, Markdown, MOBI and AZW3 become the same document model as EPUB. PDF and comics use the page-based path of section 7.2, where each page counts as a chapter: a position is the page and an offset in the text found on it, instead of a rectangle, so that search, bookmarks, highlights and notes work the same way everywhere. MuPDF is called through a small C layer of our own rather than the `mupdf` crate, which reads whole files into memory. Drawing a page can be stopped, because some take many seconds. CBR uses `rar-reader`, a free library in safe Rust; it cannot read archives with a password, the compression of RAR 2 and older, or most solid RAR 4 archives. Kindle books with DRM and PDF files with a password are refused with a clear message. Results are in `docs/stage-4.md`.

**December 14, 2026.** Stage 5 comes with one English dictionary inside the app, instead of dictionaries the reader installs. It is Open English WordNet 2026+ (CC BY 4.0) in a compact format of our own, with short explanations added for the small words and contractions it leaves out. It adds 7.5 MB. Installing StarDict files and other languages are postponed. Books that say they are in another language offer no lookup.

**December 14, 2026.** The app ID is now `com.ryuk.recto`, like the other apps by the same author. Nothing had been published under the old one. Copies for testing are called "Recto test" on the home screen.

**December 15, 2026.** Stage 7 started. D9 decided: syncing uses one file per device in a folder that another app keeps the same everywhere (`docs/sync.md`); the user chose this over sidecar files next to the books. Annotations now carry an id and a change time, and removals are remembered. Importers read KOReader's `.sdr` folders and the backups of ReadEra and Moon+ Reader; another app's places are found again by the text of each highlight, with its chapter and share of the book only choosing between matches.

**December 15, 2026.** Added at the user's request, after Stage 7: a Reading page with reading goals (minutes a day or a week, books a month or a year; each is off until chosen), the reading speed, the last seven days, and each month and year in reading; reading stats in a book's details; and opening PDFs locked with a password. The speed counts only words moved past while reading steadily (stretches of 20 seconds or more at 40 to 1,200 words a minute); skimming, jumping, pictures, comics and listening add time but no words. A password that opened a PDF is kept on the phone only, never in a backup or a sync file. Books finished before December 15 count as finished on the day they were last read. The user chose to keep one built-in English dictionary for good, and not to test more kinds of CBR files.

**December 16, 2026.** At the user's request, the reading speed judges each page rather than 20-second stretches. Moves are gathered into pieces of at least 80 words (a page, or a few lines scrolled), and each piece is held up against the middle of the reader's last 21 pieces: more than 2.5 times the expected time is a pause, less than 0.4 times is skimming, and only that piece is left out. A move past no words that took over 10 seconds, such as a picture, is left out and ends the piece. Chinese and Japanese are counted in characters and kept apart (`chars`, `charSeconds` in a backup); the speed shown is in whichever has more reading.

**December 16, 2026.** Added at the user's request, for reading in bed and for telling others about Recto without a server:
- "Who is this?": holding a name shows where it was first met and how often, and a sheet with the first and latest mentions. Only the text before the held place is searched, so nothing ahead is given away. A name is a few words with capitals that are seldom written in small letters in the book so far.
- Brightness below the phone's darkest: the slide goes on into a black layer over the page, up to 80%. The slide works along the left 28% of the screen when pages turn, and along the edge only when they scroll, where sliding moves the text. A hold that starts selecting is never taken for a slide.
- Warm light: a layer that takes out blue, in five steps, in the "Aa" sheet.
- Sleep timer for reading without the voice too (15, 30, 60 minutes, in the "Aa" sheet and the read-aloud bar). In its last 30 seconds the screen and the voice fade out together; then reading aloud pauses and the phone may turn the screen off. A touch while fading starts the timer again.
- Keep the screen on while reading: like the phone, or 5, 15, 30 minutes after the last touch, or always (Settings).
- Eight more themes: Linen, Sage, Rose, Mist (light), Cocoa, Forest, Slate, Ember (dark; Ember is amber on black, with almost no blue). Each meets AA contrast.
- Quote cards: Share on a selection or a note shows the passage on a clean card with the title and author, in the reader's theme or another, to share as a picture or as text. Cards and reviews carry a quiet "Read in Recto".
- A month and a year in review: a short story of pages (time, days, longest run, the book read most, books finished, the day of the week read most, speed, passages kept) ending in a picture to share. It waits at the top of the Reading page for a week after a month ends, and from December 1 to January 7 for the year; any month or year can be looked back on from its section. Pictures are shared through a FileProvider that only lends files from one cache folder. Redone the same day at the user's request, to feel full rather than empty: each page has its own deep, warm color with cream type; numbers count up; the opening shows the period's covers drifting in tilted columns; there are bars by month or day, a calendar of days read with the longest run in gold, the most read books ranked over a soft, blurred cover, finished books dealt out like cards with confetti, a dial for the pace, and one passage the reader highlighted. Pages move on after 7 seconds like a story (holding pauses; not with a screen reader). The picture to share fans out the covers above the numbers and a chart, in one of six deep looks or the reader's theme.
- The Reading page, redone with the user: at the top, today against the day's goal in a large ring, the days read in a row (and the longest this year), and the last seven days against the week before. Then the week's bars, the other goals, the pace of the last 30 days on a dial (with how long a novel takes, and the change from the 30 days before), and the year's books as a column of covers for each month against the year's goal and where it should be by today. A month and a year each say their time and days in one line; a book finished on a day shows its cover in the calendar. A look back waiting at the top is not offered again further down.
- The shelf: "+" for adding books sits at the top with search and settings; the dock holds only Shelf, Notes and Reading. A finished book's line along the bottom of its cover is full. Holding a book shows how far along it is (or when it was finished and over how long), four figures that agree (time in all, days it was read, time on each of those days, speed) and an estimate of the time left at the reader's own pace.
- One motion for changing pages, tabs, periods and filters: a 180 ms crossfade, the new page over the old. Charts in the app no longer grow in; rich motion is kept for the look backs.
- Settings ends with a sign-off: a small heart between two lines, "Recto", and "made with love by Ryuk", the heart beating once when touched.
- Reading aloud stays on the phone's own speech engines, with no voice or speech model in Recto, so it adds no size or memory. For a more natural voice the user installs an engine such as SherpaTTS and makes it the phone's default.

**December 16, 2026.** The beta is 0.9.0-beta.1, handed out by the user as APK files rather than through Play or F-Droid: one for 64-bit ARM, one for x86_64 and a universal one, signed with a release key kept outside the repository (`~/.config/recto/`). Every later version must be signed with that key. Checked before it was built: core and app tests, lint, no internet permission, and the budgets on the S21 (148 ms cold start, 47 ms first page, 110 MB).

**December 18, 2026.** At the user's request, Recto lends minutes read per day to Mettle, the same author's habit app, so its Reading habit fills itself. A read-only provider (`ReadingTimeProvider`, `content://<app id>.reading/days`) gives each day and its seconds, nothing else: no titles, places or notes. Only apps signed with a key listed in `reading_readers.xml` may ask (`signature|knownSigner` permission, Android 12 and later); today that is Mettle's debug key. Nothing goes online; the INTERNET permission is still stripped.

**December 24, 2026.** The desktop app is started at the user's request, on the branch `desktop`, ahead of what D1 planned. It is made for Arch with niri first, then KDE and GNOME, then Windows. The toolkit is GPUI (D12), chosen by the user after comparing it with iced. Text is laid out by a typesetter of our own on top of Parley, which weighs a whole paragraph at once, hyphenates and lets small marks hang into the margin. Basic reading comes first and bigger features later. Stages, measurements and design are in `docs/desktop.md`.
