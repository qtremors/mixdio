#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Tremors and contributors
#
# Installs Mixdio from this folder for the current user, or removes it again:
#   ./install.sh
#   ./install.sh --remove
# PREFIX chooses another place than ~/.local, such as /usr/local.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
program=$prefix/bin/mixdio
entry=$prefix/share/applications/mixdio.desktop
info=$prefix/share/metainfo/io.github.qtremors.mixdio.metainfo.xml
icon=$prefix/share/icons/hicolor/256x256/apps/mixdio.png
notices=$prefix/share/doc/mixdio

tell_desktop() {
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database -q "$prefix/share/applications" || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -qtf "$prefix/share/icons/hicolor" || true
    fi
}

case "${1:-}" in
--remove)
    rm -f -- "$program" "$entry" "$info" "$icon" \
        "$notices/LICENSE.md" "$notices/THIRD-PARTY.txt" "$notices/SOURCE.txt"
    rmdir -- "$notices" 2>/dev/null || true
    tell_desktop
    echo "Mixdio is removed. Your music and your library data stay where they are."
    ;;
"")
    # Next to the old file and then in its place, so that a running copy is not disturbed.
    install -Dm755 -- "$here/mixdio" "$program.new"
    mv -f -- "$program.new" "$program"
    install -Dm644 -- "$here/mixdio.png" "$icon"
    install -Dm644 -- "$here/io.github.qtremors.mixdio.metainfo.xml" "$info"
    for notice in LICENSE.md THIRD-PARTY.txt SOURCE.txt; do
        install -Dm644 -- "$here/$notice" "$notices/$notice"
    done
    # The full path, because the desktop may not know this folder.
    install -d -- "$(dirname -- "$entry")"
    MIXDIO_EXEC=$program awk '
        BEGIN {
            exec_path = ENVIRON["MIXDIO_EXEC"]
            gsub(/\\/, "\\\\\\\\", exec_path)
            gsub(/"/, "\\\"", exec_path)
            gsub(/`/, "\\`", exec_path)
            gsub(/\$/, "\\$", exec_path)
            gsub(/%/, "%%", exec_path)
        }
        /^Exec=mixdio([[:space:]]|$)/ {
            printf "Exec=\"%s\"%s\n", exec_path, substr($0, 12)
            next
        }
        { print }
    ' "$here/mixdio.desktop" >"$entry"
    chmod 644 -- "$entry"
    tell_desktop
    echo "Mixdio is installed. Find it in your menu, or run $program"
    ;;
*)
    echo "Usage: $0 [--remove]" >&2
    exit 2
    ;;
esac
