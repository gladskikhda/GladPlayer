#!/usr/bin/env bash
# Упаковка macOS (M5-4, D10): universal GladPlayer.app и GladPlayer-<ver>-universal.dmg.
# Запуск: bash packaging/macos/package.sh [--no-sign]
set -euo pipefail

no_sign=0
for arg in "$@"; do
    case "$arg" in
        --no-sign|-NoSign) no_sign=1 ;;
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

require_tool cargo 'установите Rust toolchain'
require_tool lipo 'нужен Xcode Command Line Tools'
require_tool strip 'нужен Xcode Command Line Tools'
require_tool hdiutil 'нужен macOS'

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

# Сборка обоих таргетов (universal binary).
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-12.0}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
(cd "$root" && cargo build --release -p gladplayer-app --target aarch64-apple-darwin)
(cd "$root" && cargo build --release -p gladplayer-app --target x86_64-apple-darwin)

arm_bin="$CARGO_TARGET_DIR/aarch64-apple-darwin/release/gladplayer-app"
x86_bin="$CARGO_TARGET_DIR/x86_64-apple-darwin/release/gladplayer-app"
for bin in "$arm_bin" "$x86_bin"; do
    if [ ! -f "$bin" ]; then
        echo "package: бинарник не найден: $bin" >&2
        exit 1
    fi
done

rm -rf "$out_dir"
mkdir -p "$out_dir"
app="$out_dir/GladPlayer.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

strip -x "$arm_bin"
strip -x "$x86_bin"
lipo -create "$arm_bin" "$x86_bin" -output "$app/Contents/MacOS/gladplayer-app"
chmod +x "$app/Contents/MacOS/gladplayer-app"
lipo -info "$app/Contents/MacOS/gladplayer-app"

# Info.plist из шаблона с подстановкой версии; иконка Resources/AppIcon.icns.
tr -d '\r' < "$script_dir/Info.plist" | sed "s/@VERSION@/$version/g" > "$app/Contents/Info.plist"
cp "$root/packaging/assets/icon.icns" "$app/Contents/Resources/AppIcon.icns"

# Проверка секретов: отсутствие секретов допустимо (решение 5),
# частично заданные секреты — ошибка конфигурации.
notary_count=0
[ -n "${APPLE_ID:-}" ] && notary_count=$((notary_count + 1))
[ -n "${APPLE_TEAM_ID:-}" ] && notary_count=$((notary_count + 1))
[ -n "${APPLE_APP_PASSWORD:-}" ] && notary_count=$((notary_count + 1))

signing=0
sign_identity=""
keychain=""
prev_keychains=()
cleanup() {
    if [ "${#prev_keychains[@]}" -gt 0 ]; then
        security list-keychains -d user -s "${prev_keychains[@]}" >/dev/null 2>&1 || true
    fi
    if [ -n "$keychain" ]; then
        security delete-keychain "$keychain" >/dev/null 2>&1 || true
        rm -rf "$(dirname "$keychain")"
    fi
}
trap cleanup EXIT

if [ "$no_sign" -eq 1 ]; then
    echo 'package: --no-sign — подпись пропущена'
else
    if [ "$notary_count" -gt 0 ] && [ "$notary_count" -lt 3 ]; then
        echo 'package: неполные секреты нотаризации: нужны APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD' >&2
        exit 1
    fi
    if [ -n "${APPLE_SIGN_IDENTITY:-}" ]; then
        require_tool codesign 'нужен Xcode Command Line Tools'
        require_tool security 'нужна связка ключей macOS'
        sign_identity="$APPLE_SIGN_IDENTITY"
        signing=1
        if [ -n "${APPLE_CERT_P12:-}" ]; then
            if [ ! -f "$APPLE_CERT_P12" ]; then
                echo "package: APPLE_CERT_P12 не найден: $APPLE_CERT_P12" >&2
                exit 1
            fi
            kc_dir="$(mktemp -d)"
            keychain="$kc_dir/build.keychain-db"
            kc_password="gladplayer-$$"
            while IFS= read -r kc_line; do
                kc_line="$(printf '%s' "$kc_line" | sed 's/^[[:space:]]*"//; s/"[[:space:]]*$//')"
                [ -n "$kc_line" ] && prev_keychains+=("$kc_line")
            done < <(security list-keychains -d user)
            security create-keychain -p "$kc_password" "$keychain"
            security set-keychain-settings -lut 21600 "$keychain"
            security unlock-keychain -p "$kc_password" "$keychain"
            security import "$APPLE_CERT_P12" -k "$keychain" -P "${APPLE_CERT_PASSWORD:-}" -T /usr/bin/codesign -A >/dev/null
            # На headless CI без partition-list и включения связки в search-list
            # `codesign` зависает в ожидании GUI-диалога или падает с errSecInternalComponent.
            security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$kc_password" "$keychain" >/dev/null
            security list-keychains -d user -s "$keychain" "${prev_keychains[@]}"
        fi
    elif [ -n "${APPLE_CERT_P12:-}" ]; then
        echo 'package: APPLE_CERT_P12 задан, но APPLE_SIGN_IDENTITY не указан' >&2
        exit 1
    elif [ "$notary_count" -eq 3 ]; then
        echo 'package: секреты нотаризации заданы, но APPLE_SIGN_IDENTITY не указан' >&2
        exit 1
    else
        echo 'package: APPLE_SIGN_IDENTITY не задан — подпись пропущена'
    fi
fi

if [ "$signing" -eq 1 ]; then
    # `--timestamp` обязателен для нотаризации Apple (`notarytool`).
    app_codesign_args=(--force --deep --options runtime --timestamp --sign "$sign_identity")
    dmg_codesign_args=(--force --timestamp --sign "$sign_identity")
    if [ -n "$keychain" ]; then
        app_codesign_args+=(--keychain "$keychain")
        dmg_codesign_args+=(--keychain "$keychain")
    fi
    codesign "${app_codesign_args[@]}" "$app"
    codesign --verify --deep --strict --verbose=2 "$app"
    codesign -dv "$app" 2>&1 || true
fi

# DMG: GladPlayer.app + ярлык Applications (`ditto` сохраняет подписи, права и xattrs).
staging="$out_dir/dmg-staging"
mkdir -p "$staging"
ditto "$app" "$staging/GladPlayer.app"
ln -s /Applications "$staging/Applications"
dmg="$out_dir/GladPlayer-$version-universal.dmg"
hdiutil create -volname GladPlayer -srcfolder "$staging" -ov -format UDZO -imagekey zlib-level=9 "$dmg"
rm -rf "$staging"

if [ "$signing" -eq 1 ]; then
    codesign "${dmg_codesign_args[@]}" "$dmg"
    codesign --verify --verbose=2 "$dmg"
fi

if [ "$signing" -eq 1 ] && [ "$notary_count" -eq 3 ]; then
    require_tool xcrun 'нужен Xcode Command Line Tools'
    xcrun notarytool submit "$dmg" \
        --apple-id "$APPLE_ID" \
        --team-id "$APPLE_TEAM_ID" \
        --password "$APPLE_APP_PASSWORD" \
        --wait
    xcrun stapler staple "$dmg"
elif [ "$signing" -eq 1 ]; then
    echo 'package: APPLE_ID/APPLE_TEAM_ID/APPLE_APP_PASSWORD не заданы — нотаризация пропущена'
fi

# Контроль размера: ≤ 12 МБ сжатый артефакт (docs/07-platform.md, §3).
size="$(wc -c < "$dmg" | tr -d '[:space:]')"
limit=$((12 * 1024 * 1024))
echo "package: GladPlayer-$version-universal.dmg — $size байт"
if [ "$size" -gt "$limit" ]; then
    echo "package: артефакт превышает порог 12 МБ: GladPlayer-$version-universal.dmg ($size байт)" >&2
    exit 1
fi
echo "package: готово — $dmg, $app"
