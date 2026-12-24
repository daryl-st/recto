#!/bin/bash
# Makes the Arch package in target/arch. Installing it is up to you:
# sudo pacman -U <the file it names>
set -eu
here=$(dirname "$(readlink -f "$0")")
out=$here/../target/arch
mkdir -p "$out"
out=$(readlink -f "$out")
cd "$here/arch"
BUILDDIR=$out/build PKGDEST=$out makepkg --force --cleanbuild "$@"
BUILDDIR=$out/build PKGDEST=$out makepkg --packagelist
