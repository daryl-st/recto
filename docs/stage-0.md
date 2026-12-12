# Stage 0 measurements

December 12, 2026. Release build on a Galaxy S21 Ultra (Android 15, 1080x2400 at 120 Hz). This is a fast phone: the numbers show the design works, not that the budgets hold on the low-end target, which is still to be chosen.

| Metric | Budget | Measured |
|---|---|---|
| Cold start to library | 300 ms | 161 to 202 ms (10 runs, 2 to 3 books) |
| Tap to first page | 400 ms first open, 150 ms cached | 31, 89 and 120 ms (one run each) |
| Laying out a whole chapter | none | 17 to 62 ms for 7 to 15 pages, 269 ms for 95 pages |
| Memory while reading | 150 MB | 136 MB |
| APK, two ABIs | none | 7.0 MB |
| Page turn | no dropped frames | Not confirmed, see below |

## Page turns

Most frames were presented late. Android's frame timeline blames the display pipeline ("SurfaceFlinger deadline missed (while in HWC)") for 122 frames and the app for 1. In the sampled frames that were not waiting for a buffer, recording took under 2 ms on the UI thread. Repeat on another phone before accepting D2.

## Not done yet

- Low-end test phone, and all measurements on it
- Teardown of Moon+ Reader, ReadEra and KOReader
- Font size change, search and battery measurements
- Automated benchmarks
- Opening deep inside a long chapter lays out everything before that point first
