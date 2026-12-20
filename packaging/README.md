# Упаковка релизных артефактов

Общий вызов — из корня репозитория:

```bash
cargo run -p xtask -- package --no-sign
```

`xtask` запускает `packaging/<os>/package.*` текущей ОС, печатает имена артефактов
с SHA256; артефакты складываются в `target/package`. Без `--no-sign` подпись
выполняется, только если заданы секреты (решение 5, `docs/07-platform.md` §5);
частично заданные секреты — ошибка. Сжатый артефакт каждой ОС должен весить
≤ 12 МБ (`docs/07-platform.md` §3), размеры печатаются в конце.

## Windows (`packaging/windows/package.ps1`)

- Требуется PowerShell 5.1+, `cargo`, WiX Toolset v3 (`candle.exe`/`light.exe` в PATH
  или `Program Files (x86)\WiX Toolset v3.{14,11,10}\bin`), для подписи — `signtool.exe`
  из Windows SDK.
- Сборка: `cargo build --release -p gladplayer-app` с `RUSTFLAGS=-C target-feature=+crt-static`.
- Артефакты: `GladPlayer-<ver>-x64.msi` (per-machine, `ProgramFiles64Folder\GladPlayer`,
  ярлык в меню «Пуск») и portable `GladPlayer-<ver>-x64.zip` (exe + `LICENSE` + `README.md`).
- Секреты: `WINDOWS_CERT_PFX` (путь к `.pfx`; в CI передаётся в base64 и декодируется
  во временный файл) и `WINDOWS_CERT_PASSWORD`. Без них или с `-NoSign` —
  неподписанный артефакт с записью в лог.

## macOS (`packaging/macos/package.sh`)

- Требуется macOS, Xcode Command Line Tools (`lipo`, `hdiutil`, `codesign`, `xcrun`),
  таргеты `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- Сборка обоих таргетов, `lipo -create` → `GladPlayer.app/Contents/MacOS/gladplayer-app`,
  `Info.plist` из шаблона, `icon.icns` → `Contents/Resources/AppIcon.icns`.
- Артефакты: `GladPlayer-<ver>-universal.dmg` (внутри `GladPlayer.app` и ярлык
  `Applications`) и `GladPlayer.app`.
- Секреты: `APPLE_SIGN_IDENTITY`, `APPLE_CERT_P12` (путь к `.p12`; в CI — base64,
  декодируется во временный файл), `APPLE_CERT_PASSWORD`; для нотаризации —
  `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD`. Подпись — `codesign` с hardened
  runtime, нотаризация — `xcrun notarytool submit --wait` + `xcrun stapler staple`.
  Без секретов или с `--no-sign` — неподписанный артефакт.

## Linux (`packaging/linux/package.sh`)

- Требуется Linux x86_64, сборка в `ubuntu:20.04` (glibc 2.31), пакеты
  `libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev`, `dpkg-deb` (`dpkg-dev`),
  `appimagetool` (env `APPIMAGETOOL` или PATH), опционально `linuxdeploy`
  (env `LINUXDEPLOY` или PATH; без него зависимости не бандлятся — предупреждение).
- Артефакты: `gladplayer_<ver>_amd64.deb` (`usr/bin/gladplayer-app`, `.desktop`,
  иконки hicolor, `copyright`, `README.md`, `Depends: libasound2`) и
  `GladPlayer-<ver>-x86_64.AppImage` (AppDir с `AppRun`, `.desktop`, иконками).
- Для запуска `appimagetool`/`linuxdeploy` в контейнере без FUSE задайте
  `APPIMAGE_EXTRACT_AND_RUN=1` (скрипт включает это для `appimagetool` по умолчанию).
- `--no-sign` принимается; подпись `.deb` ключом проекта — в релизной сборке.

## CI

`.github/workflows/ci.yml`, джоб `package` — на теге `v*` и по `workflow_dispatch`:
матрица `windows-latest`, `macos-latest`, `ubuntu-latest` (Linux — в контейнере
`ubuntu:20.04`). На `workflow_dispatch` вызывается `package --no-sign`; на теге —
`package` с подписью, если секреты репозитория заданы. Артефакты загружаются
`actions/upload-artifact@v4`, джоб `release-summary` собирает `SHA256SUMS`
(формат `sha256sum`: `<hex>  <имя>`) и на теге создаёт черновик релиза
(`softprops/action-gh-release@v2`) с артефактами и `SHA256SUMS`.
