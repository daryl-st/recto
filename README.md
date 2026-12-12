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
| `docs/` | Measurements for each stage |
| `tools/` | Scripts, such as the speed check |

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE). The bundled Literata and Atkinson Hyperlegible fonts are under the SIL Open Font License; their license texts are in `android/app/src/main/assets/fonts/`.
