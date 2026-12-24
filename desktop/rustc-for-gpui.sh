#!/bin/sh
# Only for building with Rust 1.99, before 1.100 is installed: turns on the
# two library features GPUI 0.3 needs, for its own crates alone.
case " $* " in
  *" --crate-name gpui"*) RUSTC_BOOTSTRAP=1 exec "$@" -Zcrate-attr='feature(drop_guard, trim_prefix_suffix)' ;;
esac
exec "$@"
