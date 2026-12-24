#!/bin/sh
# Experiment only: GPUI 0.3 needs Rust 1.100. This lets 1.99 build it, by
# turning on the missing library features for its crates alone.
# Goes away with `rustup update`.
case " $* " in
  *" --crate-name gpui "*) RUSTC_BOOTSTRAP=1 exec "$@" -Zcrate-attr='feature(drop_guard)' ;;
  *" --crate-name gpui_platform_linux "*) RUSTC_BOOTSTRAP=1 exec "$@" -Zcrate-attr='feature(trim_prefix_suffix)' ;;
esac
exec "$@"
