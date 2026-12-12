# Recto

A fast, offline reading app for Android. No ads, no accounts, no trackers, no network permission.

Recto is at an early stage. The product, architecture and build plan are in [requirement.md](requirement.md).

## Layout

| Path | Contents |
|---|---|
| `core/` | Rust: format adapters, document model, storage, search |
| `ffi/` | UniFFI bridge between the core and Kotlin |
| `android/` | Android app |
| `corpus/` | Test books |

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE).
