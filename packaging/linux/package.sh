#!/usr/bin/env bash
# Упаковка Linux (M5-4, D10): .AppImage и .deb для x86_64.
# Запуск: bash packaging/linux/package.sh [--no-sign]
set -euo pipefail

for arg in "$@"; do
    case "$arg" in
        --no-sign|-NoSign) echo 'package: --no-sign — подпись .deb пропущена' ;;
        *)
            echo "package: неизвестный аргумент: $arg" >&2
            exit 2
            ;;
    esac
done

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$script_dir/../.." && pwd)"
out_dir="$root/target/package"

require_tool() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "package: $1 не найден: $2" >&2
        exit 1
    fi
}

arch="$(uname -m)"
if [ "$arch" != "x86_64" ]; then
    echo "package: поддерживается только x86_64 (сейчас $arch)" >&2
    exit 1
fi

require_tool cargo 'установите Rust toolchain'
require_tool dpkg-deb 'установите dpkg-dev'

appimagetool_bin="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [ -z "$appimagetool_bin" ]; then
    echo 'package: appimagetool не найден: установите appimagetool или задайте APPIMAGETOOL' >&2
    exit 1
fi
linuxdeploy_bin="${LINUXDEPLOY:-$(command -v linuxdeploy || true)}"

# Версия из [workspace.package] корневого Cargo.toml.
version="$(tr -d '\r' < "$root/Cargo.toml" | awk '
    /^\[/ { in_package = ($0 == "[workspace.package]"); next }
    in_package && /^version[[:space:]]*=/ {
        line = $0
        sub(/^version[[:space:]]*=[[:space:]]*"/, "", line)
        sub(/".*$/, "", line)
        print line
        exit
    }
')"
if [ -z "$version" ]; then
    echo 'package: версия workspace не найдена в Cargo.toml' >&2
    exit 1
fi

# Сборка из контейнера ubuntu:20.04 (glibc 2.31) — см. docs/07-platform.md, §3.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
(cd "$root" && cargo build --release -p gladplayer-app)
binary="$CARGO_TARGET_DIR/release/gladplayer-app"
if [ ! -f "$binary" ]; then
    echo "package: бинарник не найден: $binary" >&2
    exit 1
fi

rm -rf "$out_dir"
mkdir -p "$out_dir"

# .deb: usr/bin, .desktop, иконки hicolor, copyright/README, DEBIAN/control.
deb_root="$out_dir/deb-staging"
mkdir -p "$deb_root/usr/bin" \
    "$deb_root/usr/share/applications" \
    "$deb_root/usr/share/doc/gladplayer" \
    "$deb_root/DEBIAN"
install -m 755 "$binary" "$deb_root/usr/bin/gladplayer-app"
tr -d '\r' < "$script_dir/gladplayer.desktop" > "$deb_root/usr/share/applications/gladplayer.desktop"
for icon in "$root"/packaging/assets/icons/hicolor/*/apps/gladplayer.png; do
    [ -f "$icon" ] || continue
    size_dir="$(basename "$(dirname "$(dirname "$icon")")")"
    dest="$deb_root/usr/share/icons/hicolor/$size_dir/apps"
    mkdir -p "$dest"
    install -m 644 "$icon" "$dest/gladplayer.png"
done
install -m 644 "$root/README.md" "$deb_root/usr/share/doc/gladplayer/README.md"
cat > "$deb_root/usr/share/doc/gladplayer/copyright" <<'COPYRIGHT'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: GladPlayer
Source: https://github.com/gladskikhda/GladPlayer
Files: *
Copyright: 2026 Dmitriy Gladskikh
License: GPL-3.0-or-later
 On Debian systems the full text of the GNU General Public License version 3
 can be found in /usr/share/common-licenses/GPL-3.
COPYRIGHT
installed_size="$(du -sk "$deb_root/usr" | cut -f1)"
tr -d '\r' < "$script_dir/control.template" \
    | sed -e "s/@VERSION@/$version/g" \
        -e "s/@ARCH@/amd64/g" \
        -e "s/@INSTALLED_SIZE@/$installed_size/g" \
    > "$deb_root/DEBIAN/control"
chmod 644 "$deb_root/DEBIAN/control"
deb="$out_dir/gladplayer_${version}_amd64.deb"
dpkg-deb --build --root-owner-group "$deb_root" "$deb"
rm -rf "$deb_root"

# .AppImage: AppDir (usr/bin, AppRun, .desktop, иконки) + appimagetool.
appdir="$out_dir/AppDir"
staging="$out_dir/appimage-inputs"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor" "$staging"
tr -d '\r' < "$script_dir/gladplayer.desktop" > "$staging/gladplayer.desktop"
cat > "$staging/AppRun" <<'APPRUN'
#!/bin/sh
set -e
HERE="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
exec "$HERE/usr/bin/gladplayer-app" "$@"
APPRUN
chmod 755 "$staging/AppRun"
for icon in "$root"/packaging/assets/icons/hicolor/*/apps/gladplayer.png; do
    [ -f "$icon" ] || continue
    size_dir="$(basename "$(dirname "$(dirname "$icon")")")"
    dest="$appdir/usr/share/icons/hicolor/$size_dir/apps"
    mkdir -p "$dest"
    install -m 644 "$icon" "$dest/gladplayer.png"
done
# linuxdeploy и appimagetool сами являются AppImage: без FUSE (контейнер CI)
# нужен extract-and-run ДО первого их запуска.
export APPIMAGE_EXTRACT_AND_RUN="${APPIMAGE_EXTRACT_AND_RUN:-1}"
if [ -n "$linuxdeploy_bin" ]; then
    "$linuxdeploy_bin" --appdir "$appdir" \
        --executable "$binary" \
        --desktop-file "$staging/gladplayer.desktop" \
        --icon-file "$root/packaging/assets/icon.png" \
        --custom-apprun "$staging/AppRun"
else
    echo 'package: linuxdeploy не найден — зависимости не бандлятся в AppImage'
    install -m 755 "$binary" "$appdir/usr/bin/gladplayer-app"
    install -m 644 "$staging/gladplayer.desktop" "$appdir/gladplayer.desktop"
    install -m 644 "$staging/gladplayer.desktop" "$appdir/usr/share/applications/gladplayer.desktop"
    install -m 644 "$root/packaging/assets/icon.png" "$appdir/gladplayer.png"
    install -m 755 "$staging/AppRun" "$appdir/AppRun"
fi
if command -v strip >/dev/null 2>&1 && [ -f "$appdir/usr/bin/gladplayer-app" ]; then
    strip --strip-unneeded "$appdir/usr/bin/gladplayer-app" || true
fi
appimage="$out_dir/GladPlayer-$version-x86_64.AppImage"
ARCH=x86_64 "$appimagetool_bin" --no-appstream "$appdir" "$appimage"
chmod +x "$appimage"
rm -rf "$appdir" "$staging"

# Контроль размера: ≤ 12 МБ сжатый артефакт (docs/07-platform.md, §3).
limit=$((12 * 1024 * 1024))
for file in "$appimage" "$deb"; do
    size="$(wc -c < "$file" | tr -d '[:space:]')"
    echo "package: $(basename "$file") — $size байт"
    if [ "$size" -gt "$limit" ]; then
        echo "package: артефакт превышает порог 12 МБ: $(basename "$file") ($size байт)" >&2
        exit 1
    fi
done
echo "package: готово — $appimage, $deb"
