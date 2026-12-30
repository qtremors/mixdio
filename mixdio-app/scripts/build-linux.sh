#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2025-2026 Tremors and contributors
#
# Tests, builds, and packs Mixdio for this machine's architecture: a tar archive, a .deb where
# dpkg-deb is there, and checksums.
set -euo pipefail
app_root=$(cd "$(dirname "$0")/.." && pwd)
repository_root=$(cd "$app_root/.." && pwd)
if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
    case "$CARGO_TARGET_DIR" in
        /*) target_directory=$CARGO_TARGET_DIR ;;
        *) target_directory="$PWD/$CARGO_TARGET_DIR" ;;
    esac
    export CARGO_TARGET_DIR=$target_directory
else
    target_directory="$app_root/target"
fi
cd "$app_root"
profile=${1:-release}
if [[ "$profile" != release && "$profile" != debug ]]; then
    printf 'Usage: %s [release|debug]\n' "$0" >&2
    exit 2
fi
cargo test --locked -p mixdio-core
arguments=(build --locked -p mixdio)
if [[ "$profile" == release ]]; then arguments+=(--release); fi
# Leave the folders of this machine, and with them the name of its user, out of the program.
separator=$'\x1f'
flags="--remap-path-prefix=$repository_root=mixdio$separator--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"
flags+="$separator--remap-path-prefix=$target_directory=target"
if [[ -n "${RUSTFLAGS:-}" ]]; then flags="${RUSTFLAGS// /$separator}$separator$flags"; fi
CARGO_ENCODED_RUSTFLAGS=$flags cargo "${arguments[@]}"
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml | head -1)
if [[ -z "$version" ]]; then
    printf 'Error: could not read workspace version from Cargo.toml\n' >&2
    exit 1
fi
architecture=$(uname -m)
case "$architecture" in
    x86_64) architecture=x64 ;;
    aarch64) architecture=arm64 ;;
esac
suffix=""
if [[ "$profile" == debug ]]; then suffix="-debug"; fi
name="Mixdio-$version-linux-$architecture$suffix"
mkdir -p dist
staging=$(mktemp -d "$PWD/dist/linux-package.XXXXXX")
trap 'rm -rf -- "$staging"' EXIT
mkdir "$staging/$name"
install -m 755 "$target_directory/$profile/mixdio" "$staging/$name/mixdio"
cp "$repository_root/"{LICENSE.md,README.md,RELEASES.md,CHANGELOG.md,PRIVACY.md} "$staging/$name/"
cp packaging/linux/{install.sh,mixdio.desktop} "$staging/$name/"
metainfo=io.github.qtremors.mixdio.metainfo.xml
sed -e "s/@VERSION@/$version/" -e "s/@DATE@/$(date -u +%F)/" "packaging/linux/$metainfo" \
    > "$staging/$name/$metainfo"
cp "$repository_root/assets/Mixdio-256.png" "$staging/$name/mixdio.png"
rust_target=$(rustc -vV | sed -n 's/^host: //p')
cargo run --quiet --locked -p mixdio-core --example notices -- "$rust_target" \
    "$staging/$name/THIRD-PARTY.txt"
cat > "$staging/$name/SOURCE.txt" <<INFO
Mixdio $version is licensed GPL-3.0-only; see LICENSE.md.
Its complete source code is free to download:
https://github.com/qtremors/mixdio/tree/v$version

It has the application, build scripts, lockfile, and shaders. The lockfile names the exact
version of every dependency, and Cargo downloads their sources from https://crates.io.
INFO
cat > "$staging/$name/START-HERE.txt" <<'INFO'
Try it:     ./mixdio
Install it: ./install.sh            for you alone, in ~/.local
Remove it:  ./install.sh --remove   which keeps your music and your library

Mixdio needs a Vulkan driver, ALSA, Fontconfig, and X11 or Wayland, which most desktops
have. A session D-Bus brings media keys, and a desktop portal the folder picker; without
one, folders can be typed. If it does not start, run it in a terminal to see why.

Licensed under GNU GPL v3; see LICENSE.md. THIRD-PARTY.txt has the licenses of included
work. SOURCE.txt says where the source code is.
INFO
tar -C "$staging" -czf "dist/$name.tar.gz" "$name"
(cd dist && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
printf 'Created dist/%s.tar.gz\n' "$name"

if [[ "$profile" == release ]] && command -v dpkg-deb >/dev/null; then
    root="$staging/deb"
    install -Dm755 "$staging/$name/mixdio" "$root/usr/bin/mixdio"
    install -Dm644 "$staging/$name/mixdio.desktop" "$root/usr/share/applications/mixdio.desktop"
    install -Dm644 "$staging/$name/$metainfo" "$root/usr/share/metainfo/$metainfo"
    install -Dm644 "$staging/$name/mixdio.png" \
        "$root/usr/share/icons/hicolor/256x256/apps/mixdio.png"
    for notice in LICENSE.md THIRD-PARTY.txt SOURCE.txt; do
        install -Dm644 "$staging/$name/$notice" "$root/usr/share/doc/mixdio/$notice"
    done
    cat > "$root/usr/share/doc/mixdio/copyright" <<'COPYRIGHT'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Mixdio
Source: https://github.com/qtremors/mixdio

Files: *
Copyright: 2025-2026 Tremors and contributors
License: GPL-3.0-only
 On Debian systems, the full text is in /usr/share/common-licenses/GPL-3.
 The licenses of included work are in THIRD-PARTY.txt beside this file.
COPYRIGHT
    # Libraries that are only looked for while the app runs are not found by dpkg-shlibdeps.
    needed="libvulkan1, libfontconfig1"
    fallback="libc6, libasound2t64 | libasound2, libxcb1, libxkbcommon0, libxkbcommon-x11-0"
    if command -v dpkg-shlibdeps >/dev/null; then
        mkdir -p "$staging/shlibs/debian"
        printf 'Source: mixdio\n\nPackage: mixdio\nArchitecture: any\n' > "$staging/shlibs/debian/control"
        shlib_err="$staging/shlibs/stderr.log"
        if shlib_out=$(cd "$staging/shlibs" && dpkg-shlibdeps -O "$root/usr/bin/mixdio" 2>"$shlib_err"); then
            linked=$(printf '%s\n' "$shlib_out" | sed -n 's/^shlibs:Depends=//p')
            if [[ -n "$linked" ]]; then
                needed="$linked, $needed"
            else
                printf 'Warning: dpkg-shlibdeps returned no shared library dependencies; using fallback list.\n' >&2
                needed="$fallback, $needed"
            fi
        else
            printf 'Warning: dpkg-shlibdeps failed; using fallback dependency list.\n' >&2
            if [[ -s "$shlib_err" ]]; then
                cat "$shlib_err" >&2
            fi
            needed="$fallback, $needed"
        fi
    else
        needed="$fallback, $needed"
    fi
    mkdir "$root/DEBIAN"
    cat > "$root/DEBIAN/control" <<CONTROL
Package: mixdio
Version: $version
Section: sound
Priority: optional
Architecture: $(dpkg --print-architecture)
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $needed
Recommends: mesa-vulkan-drivers, xdg-desktop-portal
Maintainer: Tremors <187791921+qtremors@users.noreply.github.com>
Homepage: https://qtremors.github.io/mixdio/
Description: Play the music on this computer
 A music player for the files you own, with albums, playlists, synchronized
 lyrics, tag editing, and an equalizer. It has no accounts and no ads, and
 never goes online by itself.
CONTROL
    dpkg-deb --root-owner-group -Zxz --build "$root" "dist/$name.deb" >/dev/null
    (cd dist && sha256sum "$name.deb" > "$name.deb.sha256")
    printf 'Created dist/%s.deb\n' "$name"
fi
