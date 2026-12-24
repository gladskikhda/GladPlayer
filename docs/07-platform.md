# 07. Платформы, сборка, поставка

## 1. Матрица

| | Windows | macOS | Linux |
|---|---|---|---|
| Минимум | 10 21H2 | 12 Monterey | glibc 2.31 (Ubuntu 20.04) |
| Архитектуры | x86_64, aarch64 | arm64, x86_64 | x86_64, aarch64 |
| Оконная система | Win32 | Cocoa | X11, Wayland |
| Аудио | WASAPI shared | CoreAudio | PipeWire, PulseAudio, ALSA |
| Шрифты | Segoe UI | SF Pro Text | Inter / Cantarell |
| Медиа-клавиши | SMTC | MPRemoteCommandCenter | MPRIS |

## 2. Зависимости времени сборки

- Rust stable, канал фиксируется в `rust-toolchain.toml`.
- Windows: MSVC toolchain, статический CRT — Visual C++ Redistributable не нужен. Флаг
  `RUSTFLAGS=-C target-feature=+crt-static` задан в Windows-джобах CI и в
  `packaging/windows/package.ps1` (в PowerShell: `$env:RUSTFLAGS='-C target-feature=+crt-static'`).
- macOS: Xcode CLT; `MACOSX_DEPLOYMENT_TARGET=12.0`.
- Linux: `libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`; в runtime — только `libasound`.
  Оба пути (X11 и Wayland) тестируются, Wayland не должен требовать X11-фолбэка. Упаковка — в
  контейнере `ubuntu:20.04` (glibc 2.31), нужны `dpkg-deb`, `appimagetool` и при наличии
  `linuxdeploy` (бандлит зависимости в AppImage; без него — понятное предупреждение).

## 3. Артефакты

| Платформа | Формат | Примечание |
|---|---|---|
| Windows | `GladPlayer-<ver>-x64.msi` + `GladPlayer-<ver>-x64.zip` | MSI ставит в `ProgramFiles64Folder\GladPlayer`, ярлык в меню «Пуск», per-machine; portable — exe + LICENSE + README; статический CRT; без установщика зависимостей; UPX не применять |
| macOS | `GladPlayer-<ver>-universal.dmg` + `GladPlayer.app` | universal binary (`arm64` + `x86_64`, `lipo`), `Info.plist` (`dev.gladskikh.gladplayer`, macOS 12+), иконка `Contents/Resources/AppIcon.icns`; DMG с ярлыком `Applications`; нотаризация обязательна при наличии секретов |
| Linux | `GladPlayer-<ver>-x86_64.AppImage` + `gladplayer_<ver>_amd64.deb` | x86_64; AppImage (AppDir: `usr/bin/gladplayer-app`, `AppRun`, `.desktop`, иконки hicolor) — основной; `.deb` (бинарь, `.desktop`, иконки hicolor, `copyright`/`README`, `Depends: libasound2`); сборка в `ubuntu:20.04` (glibc 2.31), `dpkg-deb`, `linuxdeploy`/`appimagetool` |
| Все | `SHA256SUMS` | в релизе |

Цель по размеру: ≤ 12 МБ на платформу (сжатый артефакт). Контроль в CI.

Финальная иконка лежит в `packaging/assets/` (`GladPlayer.svg`, `macOS.svg`,
`Windows.svg`, `icon.png`, `icon.ico`, `icon.icns`, `icon.rgba`,
`icon_macos.rgba`, `icons/hicolor/`); на macOS `icon.icns` и `icon_macos.rgba`
содержат стандартные поля сетки macOS (≈828/1024), а при запуске из бандла
`GladPlayer.app` используется `Contents/Resources/AppIcon.icns`. Производные
растры пересобирает `packaging/assets/make_icon.py`. Скрипты упаковки —
`packaging/<os>/package.*`, вызов — `cargo run -p xtask -- package [--no-sign]`.

## 4. CI

```
lint      → fmt, clippy -D warnings, cargo-deny (лицензии, advisories)
test      → матрица {windows, macos, ubuntu} × {debug, release}
bench     → ubuntu, `cargo bench --workspace`, артефакт `bench-report.md` (пороги и вердикты); RSS/CPU — вручную по `docs/08-quality.md` §3.1
package   → по тегу v* и workflow_dispatch: матрица {windows, macos, ubuntu}
            (`xtask package`, Linux — в контейнере ubuntu:20.04), артефакты ОС;
            сводный джоб release-summary — `SHA256SUMS` и черновик релиза (на теге)
```

Любой PR — зелёные `lint` и `test` на трёх ОС. Бенчмарки не блокируют, но регрессия
более 10 % по бюджету из `00-product.md` требует объяснения в описании PR.

## 5. Подпись

- **Статус на v1.0.0:** подпись Windows выполняется вручную позже на самой
  Windows (сертификат есть); подпись и нотаризация macOS отсутствуют и вынесены
  в бэклог (`docs/09-roadmap.md`).
- Windows: Authenticode (`signtool /fd SHA256` с timestamp), сертификат в секретах CI:
  `WINDOWS_CERT_PFX` (base64-кодированный `.pfx`, CI декодирует во временный файл)
  и `WINDOWS_CERT_PASSWORD`. Без секретов или с `-NoSign`/`--no-sign` собирается
  неподписанный артефакт (решение 5), это пишется в лог.
- macOS: `codesign --force --deep --options runtime` с `APPLE_SIGN_IDENTITY`
  (сертификат из `APPLE_CERT_P12` — base64-кодированный `.p12`, CI декодирует во
  временный файл, — и `APPLE_CERT_PASSWORD` импортируется во временную связку ключей),
  затем `xcrun notarytool submit --wait` + `xcrun stapler staple`
  при `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD`. Без секретов или с
  `--no-sign` собирается неподписанный артефакт (решение 5), это пишется в лог;
  частично заданные секреты — ошибка. Микрофон и прочие entitlements не нужны:
  воспроизведение вывода разрешений не требует.
- Linux: подпись `.deb` ключом проекта; для AppImage — публикация SHA256. Скрипт
  `packaging/linux/package.sh` принимает `--no-sign`; подпись `.deb` — в релизной сборке.

## 6. Особенности платформ

**Windows.** Frameless-окна; при ресайзе плейлиста добавляем `WS_THICKFRAME`.
Aero Snap для окон без системной рамки недоступен — ограничение принято (ADR-0005).
Медиа-клавиши — через SMTC.

**macOS.** Три окна уровня `normal`, не `NSPanel`. `Cmd+Q` — выход, `Cmd+W` — скрыть окно.
Тема следует `NSAppearance`, если в настройках `system`.

**Linux.** Wayland не даёт ни глобальных горячих клавиш, ни позиции окна: на Wayland позиции
окон не применяются и не сохраняются, размер плейлиста сохраняется; под X11 позиции
применяются и сохраняются. X11-фолбэк для Wayland не требуется. MPRIS обязателен — иначе
медиа-клавиши не работают в GNOME и KDE. ALSA — запасной вывод без эксклюзивного режима.

## 7. Локализация

- Языки: `ru`, `en`. Строки в `ui/i18n/{ru,en}.toml`, ключ вида `player.transport.play`.
- Плюрализация: для русского три формы (1 / 2–4 / 5+), для английского две.
- Язык по умолчанию — `ru` (`config.ui.language`, см. `docs/06-persistence.md` §3);
  переключается в окне «О программе» (`F1`) без перезапуска: меняются все открытые
  окна, заголовки ОС и уже показанные сообщения.
- Строки, живущие в состоянии между кадрами (ошибка, счётчик прерываний), переводятся
  при отрисовке, а не хранятся готовым текстом (D5).
- `cargo run -p xtask -- lint-i18n` проверяет паритет таблиц `ru`/`en`, существование
  ключей в вызовах `i18n::t*` и отсутствие строковых литералов в разметке; входит в
  Definition of Done (`AGENTS.md`, §5).
- Макет рассчитан на запас +30 % по длине строки.
