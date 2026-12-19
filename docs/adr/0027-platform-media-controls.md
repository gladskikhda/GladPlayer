# 0027. Платформенное медиауправление: официальные биндинги и узкий unsafe

Статус: принято

Контекст: в M5-2 нужны системный медиа-виджет и медиаклавиши на трёх ОС —
MPRIS на Linux, SMTC на Windows, `MPRemoteCommandCenter` +
`MPNowPlayingInfoCenter` на macOS (D4–D5 спеки M5). `egui-winit` 0.32.3 не
превращает `NamedKey::{MediaPlayPause, MediaStop, MediaTrackNext,
MediaTrackPrevious}` в `egui::Key`, поэтому клавиши и системные кнопки
приходят только через нативные API платформы. Официальные крейты этих API
уже лежат в `Cargo.lock` транзитивно (`zbus` — через `accesskit_unix`/atspi,
`windows` — через `accesskit_windows`/cpal, `objc2`/`objc2-foundation`/
`block2` — через rfd/egui, `raw-window-handle` — через winit), так что
прямые зависимости не добавляют новых крейтов в граф. Часть их API
(`ISystemMediaTransportControlsInterop::GetForWindow`, `msg_send!`)
требует `unsafe`, а workspace-линт `unsafe_code = "forbid"` его запрещает.
Владелец одобрил узкий `unsafe` в медиа-бэкендах (открытое решение 2 M5,
19.12.2026) при соблюдении INV-6.

Решение: использовать официальные биндинги — `zbus` 5.13.2 на Linux,
`windows` 0.61.3 + `raw-window-handle` 0.6 на Windows, `objc2` 0.6.5 +
`objc2-foundation` 0.3.2 + `block2` 0.6.2 на macOS — с узким `unsafe` только
в `app/src/media/{windows,macos}.rs` (комментарий `// SAFETY:` и упоминание
в PR), сменив линт workspace `unsafe_code` с `forbid` на `deny` и разрешив
`#[allow(unsafe_code)]` только этим двум модулям; `app/src/media/linux.rs`
и общая модель (`app/src/media/mod.rs`) остаются безопасными.

Следствия: все четыре крейта становятся прямыми зависимостями `app`
(отдельными коммитами, INV-7): `zbus` — только под `cfg(target_os =
"linux")`, `windows` и `raw-window-handle` — под Windows, `objc2*`/`block2` —
под macOS; новых транзитивных крейтов в `Cargo.lock` нет. Вес по `.crate`
из локального кэша: `zbus` 174 КБ (ниже порога 200 КБ INV-7; вместе с
`zbus_macros` 39 КБ, `zvariant` 92 КБ, `zbus_names` 18 КБ — они уже в дереве
через atspi), `raw-window-handle` 20 КБ, `block2` 35 КБ, `objc2` 277 КБ,
`objc2-foundation` 345 КБ, `windows` 9,37 МБ — последний уже в дереве через
`accesskit_windows`/cpal, включаются только нужные фичи (`Media`,
`Foundation`, `Win32_System_WinRT`, `Win32_Foundation`); лицензии — MIT и
Apache-2.0, `cargo deny check` остаётся зелёным. Linux работает без
`libdbus` (чистый Rust `zbus` поверх сокета сессии) — нативная библиотека
не нужна. Отключение медиа-API (нет D-Bus сессии, SMTC не создался, CLI без
app bundle на macOS) не роняет приложение: `MediaService` пишет `warn!` и
работает без сервиса; колбэки бэкендов не блокируют UI — действия идут
через канал и `request_repaint`, UI забирает `try_recv` (INV-4). Виджет
управляет только PlayPause/Play/Pause/Stop/Next/Previous и показывает
метаданные/статус/позицию; перемотка и громкость из системного виджета не
поддерживаются (решение владельца 3). Каждое будущее расширение `unsafe`
сверх `app/src/media/{windows,macos}.rs` снова требует ADR.

Альтернативы: безопасная обёртка `souvlaki` — отвергнуто: новая тяжёлая
зависимость, на Linux тянет `libdbus`, а нужного объёма (метаданные,
позиция, статус, шесть действий) и так хватает в официальных биндингах;
только локальные медиаклавиши через winit — отвергнуто: системный
медиа-виджет на macOS/Windows и MPRIS в GNOME/KDE обязательны по AC M5-2;
свой FFI на C — отвергнуто: дублирует сгенерированные официальные биндинги
и расширяет поверхность `unsafe`; оставить `unsafe_code = "forbid"` и
отказаться от медиа-сервисов — отвергнуто владельцем (решение 2).
