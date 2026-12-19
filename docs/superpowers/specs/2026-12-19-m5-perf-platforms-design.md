# M5 «Производительность и платформы» — дизайн-спека

Дата: 2026-12-19. Задачи M5-1…M5-4 из `docs/09-roadmap.md` (§M5).
Связанные документы: `docs/00-product.md` (§Бюджеты ресурсов),
`docs/02-ui-spec.md` (§6), `docs/03-architecture.md` (§1, §2),
`docs/06-persistence.md` (§3), `docs/07-platform.md` (§1–§6),
`docs/08-quality.md` (§2–§4, §8), `docs/09-roadmap.md` (§M5).

---

## 1. Контекст и границы

Что есть в коде к 2026-12-19:

- **Бюджеты.** В `docs/08-quality.md` §3 перечислены десять бенчмарков;
  девять из них есть в коде (`ui/benches/{frame,scroll}.rs`,
  `library/benches/{filter,tags,import}.rs`,
  `audio/benches/{eq,spectrum,resample,callback}.rs`). Бенчмарка `startup`
  (`xtask/src/bench_start.rs`) и команд `xtask bench-start`, `bench-scan`,
  `bench-compare`, `package` нет. CI-джоб `bench` только собирает бенчмарки
  (`cargo bench --no-run`) и ничего не измеряет. Отчётов в `docs/reports/` нет.
  `docs/adr/0010-rss-budget-overrun.md` фиксирует RSS 168 МБ против бюджета
  45 МБ и оставляет расследование в issue #14. В `00-product.md` девять
  бюджетных строк, в `09-roadmap.md` AC M5-1 говорит «все шесть метрик».
- **Медиаклавиши.** Платформенных интеграций нет. `egui-winit` 0.32.3 не
  переводит `winit::keyboard::NamedKey::{MediaPlayPause, MediaStop,
  MediaTrackNext, MediaTrackPrevious}` в `egui::Key`, поэтому клавиша теряется
  даже при фокусе в окне. `Command::Next`/`Command::Prev` в `audio` есть, но
  приложением не используются: смена трека бывает только автоматической по
  `TrackEnded`. В `Playlist` уже есть `next_index`/`prev_index`/`set_current`
  и история переходов.
- **Wayland и HiDPI.** В `eframe` включены фичи `wayland` и `x11`. В `winit`
  на Wayland `outer_position()` возвращает `NotSupported`, а
  `set_outer_position()` — no-op; `drag_window()` работает. Приложение же
  сохраняет позицию из `outer_rect`, применяет её в `layout::positions` и
  `ensure_on_screen`, не различая Wayland и X11. `theme::snap` округляет до
  целых логических пунктов, а не физических пикселей; размер окна не кратен
  физическому пикселю (420×170 при 125 % — это 525×212,5 px). Тестов на
  дробный `pixels_per_point` нет, golden-снимки сняты при 1.0.
  `theme::set_user_scale`/`USER_SCALE` в `ui::theme` не вызывается, поля
  `ui.scale` в `config.toml` и `docs/06-persistence.md` нет.
- **Упаковка.** В репозитории нет упаковочных манифестов, скриптов и иконки
  приложения. CI-джоб `package` по тегу `v*` собирает на ubuntu только
  `target/release/gladplayer-app` и кладёт бинарь артефактом. README
  фиксирует динамическую CRT на Windows (нужен Visual C++ Redistributable),
  хотя `docs/07-platform.md` §2 требует статический CRT. Нет `.msi`/`.zip`,
  `.dmg`/`.app`/universal/нотаризации, `.AppImage`/`.deb`, `SHA256SUMS`.
  Workspace запрещает `unsafe` (`unsafe_code = "forbid"`).

M5-1…M5-4:

| Входит | Не входит |
|---|---|
| M5-1: недостающие измерения (`startup`, отчёт по бенчмаркам и ресурсам), приведение `00-product`/`07-platform`/`08-quality` к фактическим командам, исправление метрик, выходящих за бюджет, отчёт в PR | изменение бюджетов без ADR (INV-12); автоматические блокирующие пороги в CI для всех бенчмарков; изменение `audio/callback.rs` без отдельного решения |
| M5-2: медиаклавиши Play/Pause, Next, Prev и метаданные/состояние в MPRIS (GNOME/KDE), SMTC (Windows), `MPRemoteCommandCenter` + `MPNowPlayingInfoCenter` (macOS) | другие глобальные горячие клавиши, трей, кнопки prev/next в окне проигрывателя, громкость/перемотка из системного виджета, Media Session в браузере |
| M5-3: Wayland без X11-фолбэка (в рамках `eframe`), отказ от позиционирования на Wayland, привязка геометрии и размеров окон к физической пиксельной сетке, проверка 125/150/200 % | дробный системный масштаб через `ui.scale` в конфиге, собственный оконный цикл, переезд с `eframe` (ADR-0007), новые golden-снимки в CI |
| M5-4: иконка приложения, статический CRT на Windows, `xtask package`, `.msi` + portable `.zip`, `.dmg` + `.app` (universal) + нотаризация, `.AppImage` + `.deb`, `SHA256SUMS`, CI-матрица по тегу | автообновление, магазины приложений, подпись Linux-пакета вне CI, aarch64 Windows/Linux (отдельно, если потребуется) |

AC из `docs/09-roadmap.md`:

- M5-1: все шесть метрик в пределах бюджета, отчёт в PR.
- M5-2: медиа-клавиши работают в GNOME, KDE, Windows, macOS.
- M5-3: интерфейс не размыт, координаты целые, шрифты не «плывут» на
  125 %, 150 %, 200 %.
- M5-4: установка и запуск на чистой ВМ каждой ОС.

---

## 2. Подходы

### 2.1. Бюджеты: измерять инструментом и фиксировать отчёт

**Вариант A (рекомендуется):** добавить недостающие команды `xtask`
(`bench-start`, `bench-report`), измерять критерии как сейчас, ресурсные
метрики (RSS/CPU) — по описанной процедуре на доступной машине и фиксировать
в отчёте PR (и `docs/reports/2026-12-19-m5-budgets.md`). CI-джоб `bench`
запускает бенчмарки и складывает отчёт артефактом, но не блокирует PR
порогом: раннеры CI шумные, `docs/07-platform.md` §4 уже говорит, что
бенчмарки не блокируют, а регрессия > 10 % требует объяснения.

**Вариант B:** превратить бюджеты в `assert!`-тесты CI. Отвергается:
`criterion` на общих раннерах даёт разброс, тест на время — источник
флаки-падений; бюджет — оценка, а не функциональный тест. Документы
`docs/08-quality.md` §1 уже относят бенчмарки к отдельному уровню.

Расхождения, которые устраняются попутно:
- `docs/00-product.md`: ссылку `xtask bench-scan` заменить на существующий
  бенчмарк `import_10k` (`library/benches/import.rs`); `xtask bench-start`
  становится существующей командой.
- `docs/08-quality.md` §8: `xtask bench-compare` не существует — описать
  реальный процесс сравнения через встроенные baseline-ы `criterion`
  (`cargo bench --workspace -- --save-baseline prev` / `--baseline prev`) и
  отчёт `xtask bench-report`.
- `docs/07-platform.md` §4: джоб `bench` описать фактически (запуск
  бенчмарков и отчёт-артефакт).
- `docs/03-architecture.md` §1: список команд `xtask` привести к фактическому.

### 2.2. Медиаклавиши: тонкий слой `app` над платформенными API

**Вариант A (рекомендуется):** свой модуль `app/src/media/` с общей моделью
(`MediaAction`, `MediaSnapshot`, `MediaService`) и тремя платформенными
бэкендами через официальные Rust-биндинги:
- Linux — `zbus` 5.13.2 (уже в `Cargo.lock` транзитивно через
  `accesskit_unix`; чистый Rust, без `libdbus` в runtime);
- Windows — `windows` 0.61.3 (уже в дереве; нужны фичи `Media`,
  `Win32_System_WinRT`, `Foundation`);
- macOS — `objc2` 0.6.5 + `objc2-foundation` 0.3.2 + `block2` 0.6.2 (уже в
  дереве через `rfd`/`egui`), классы `MPRemoteCommandCenter` и
  `MPNowPlayingInfoCenter` фреймворка `MediaPlayer`.

Платформенные вызовы на Windows (`ISystemMediaTransportControlsInterop::
GetForWindow` помечен `unsafe` в `windows`) и macOS (`msg_send!` в `objc2`)
требуют узкого `unsafe` в нашем коде. Workspace-линт `unsafe_code` меняется
с `forbid` на `deny`, `#[allow(unsafe_code)]` ставится только на модули
`app/src/media/windows.rs` и `app/src/media/macos.rs`; каждый блок
сопровождается `// SAFETY:` (INV-6) и описывается в ADR-0027.

**Вариант B:** готовая безопасная обёртка (`souvlaki` или подобная).
Отвергается как основной: новая внешняя зависимость с непрозрачным
внутренним выбором (на Linux многие обёртки тянут `dbus`/`libdbus` —
нарушение `docs/07-platform.md` §2), меньше контроля над метаданными и
версиями. Остаётся запасным, если владелец не разрешит узкий `unsafe`.

**Вариант C:** только локальные клавиши через winit/egui. Отвергается:
`egui-winit` не доставляет медиаклавиши как `egui::Key`, а GNOME/KDE и
Windows отдают их системным сервисам (MPRIS/SMTC), а не окну.

Общая схема: колбэк бэкенда кладёт `MediaAction` в канал и будит UI через
`egui::Context::request_repaint()`; `PlayerApp::update` забирает действия
`try_recv` (INV-4), применяет их теми же функциями транспорта, что и
кнопки/клавиатура, и публикует `MediaSnapshot` при смене трека/состояния и
раз в секунду при воспроизведении. Состояние остаётся в `AppState` (INV-5);
UI ничего не знает о платформенных API.

### 2.3. Wayland и HiDPI: исправлять геометрию в `app`, рендер оставить egui

**Вариант A (рекомендуется):** `egui`/`wgpu` уже рисуют в физических
пикселях; `epaint` округляет растр глифов до целого физического пикселя и
выравнивает прямоугольники/штрихи по пиксельной сетке
(`round_rects_to_pixels`). Наша ошибка — логические координаты и целые
логические пункты в собственной раскладке (`theme::snap`) и применение
позиций на Wayland. Исправляем:

- чистая функция привязки логической величины к физической пиксельной сетке
  (`snap_pixels(value, pp) = (value * pp).round() / pp`) для позиций и
  изменения размера; размер окна округляется вверх до целого физического
  пикселя;
- определение платформы по `RawDisplayHandle` (`HasDisplayHandle` реализован
  у `CreationContext<'_>` и `eframe::Frame`; `winit::raw_window_handle`
  реэкспортирует тот же `raw-window-handle` 0.6): на Wayland позиционирование
  не отправляется и не сохраняется, размер плейлиста сохраняется;
- тесты чистых функций при `pp = 1.0, 1.25, 1.5, 2.0` и ручная проверка на
  Windows и Wayland (GNOME/KDE).

**Вариант B:** менять `pixels_per_point`/`zoom_factor` под целый масштаб.
Отвергается: интерфейс перестанет соответствовать системному масштабу
(125 % превратится в 100 % или 200 %).

**Вариант C:** форк/замена `egui`/`eframe`. Отвергается: ADR-0007.

### 2.4. Упаковка: платформенные скрипты, диспетчер `xtask package`, CI по тегу

**Вариант A (рекомендуется):** каталог `packaging/` с шаблонами и скриптами
по ОС; `xtask package` (без новых зависимостей) проверяет окружение и
запускает скрипт текущей ОС. Сборка подписи/нотаризации — условные шаги по
секретам CI: без секретов собирается неподписанный артефакт для ручной
проверки, с секретами — подпись/нотаризация; релизный тег требует секреты.
Статический CRT на Windows включается флагом `RUSTFLAGS=-C
target-feature=+crt-static` в CI (файл `.cargo/config.toml` локальный и в
git не входит — `.git/info/exclude`), команда ручной сборки описана в
README. Сборка Linux ведётся в контейнере `ubuntu:20.04` (glibc 2.31 —
требование `docs/07-platform.md` §1) на раннере `ubuntu-latest`.

**Вариант B:** всё в одном CI-файле без `packaging/`. Отвергается: локальная
упаковка и ручная проверка невоспроизводимы, шаблоны негде хранить.

---

## 3. Решения

### D1. M5-1: `xtask bench-start` и замер холодного старта

- `app/src/startup.rs` (новый): `StartupProbe` с моментом старта `Instant` и
  необязательным путём отчёта. `main` фиксирует `Instant::now()` первым
  действием и передаёт его в `PlayerApp::new`; путь берётся из
  `SLATE_STARTUP_REPORT`. В первом `PlayerApp::update` (до отрисовки кадра)
  `StartupProbe` пишет миллисекунды в файл и отправляет
  `ViewportCommand::Close` — процесс завершается сам.
- `xtask/src/bench_start.rs`: команда `cargo run -p xtask -- bench-start
  [--exe <path>] [--runs N]` (по умолчанию `N = 10`, путь —
  `target/release/gladplayer-app(.exe)` с учётом `CARGO_TARGET_DIR`). Для
  каждого запуска задаёт `SLATE_STARTUP_REPORT` во временный файл, ждёт
  выхода, читает число; печатает прогоны, медиану и вердикт относительно
  порога ≤ 300 мс (`docs/00-product.md`). При превышении — код возврата 1.
  Медиана и подбор исполняемого файла — чистые функции с тестами.
- `SLATE_STARTUP_REPORT` документируется в `docs/08-quality.md` §7 как
  диагностический флаг (рядом с `SLATE_THEME`/`SLATE_AUDIO_NULL`).

### D2. M5-1: `xtask bench-report` и отчёт

- `xtask/src/bench_report.rs`: читает `estimates.json` Criterion из каталога
  (`--dir <path>`, по умолчанию `CARGO_TARGET_DIR`/`target` + `/criterion`),
  берёт `mean.point_estimate` для девяти именованных метрик и печатает
  markdown-таблицу «метрика — измерено, мс — порог, мс — вердикт»; пороги —
  константы модуля, совпадающие с `docs/08-quality.md` §3; опция `--out
  <file>` пишет таблицу в файл. Разбор `estimates.json` — минимальный
  (без новой зависимости, INV-7), с тестами на образце файла и на
  отсутствующих данных (явная ошибка, а не тихий ноль).
- CI-джоб `bench` (`.github/workflows/ci.yml`): вместо `cargo bench
  --workspace --no-run` запускает `cargo bench --workspace`, затем `cargo run
  -p xtask -- bench-report --out target/bench-report.md` и загружает отчёт
  артефактом (`actions/upload-artifact@v4`); джоб не падает из-за превышения
  порога (отчёт — для PR), но падает, если бенчмарк не собрался/упал.
- `startup` в отчёт Criterion не входит (он измеряется `bench-start` и
  медианой в PR); в `docs/08-quality.md` §3 это отмечено явно.

### D3. M5-1: ресурсные метрики и RSS

- Шесть ресурсных метрик `docs/00-product.md` (старт, RSS пустого и
  плейлиста 50 000, CPU простоя, CPU воспроизведения без EQ и с EQ)
  измеряются на release-сборке по процедуре, которая добавляется в
  `docs/08-quality.md` §3.1: Windows — Task Manager/Process Explorer или
  `Get-Process`, Linux — `pidstat`/`ps`, macOS — Activity Monitor/`ps`;
  условия (плейлист, пауза, воспроизведение, длительность окна измерения)
  фиксируются в отчёте. Для измерения воспроизведения допустим
  `SLATE_AUDIO_NULL=1`, если устройство недоступно; это отмечается в отчёте.
- Результат — `docs/reports/2026-12-19-m5-budgets.md` (таблица всех
  бенчмарков и шести ресурсных метрик с окружением и командами) и
  таблица в PR M5-1.
- `docs/adr/0010-rss-budget-overrun.md` разрешается по итогам замера:
  если источник превышения найден и устранён — бюджет выполнен; если нет —
  новый ADR (заменяет 0010) фиксирует измеренный пол и новые пороги. Без
  ADR порог 45/90 МБ не меняется (INV-12).

### D4. M5-2: общая модель медиауправления

- `app/src/media/mod.rs`:
  - `pub enum MediaAction { PlayPause, Play, Pause, Stop, Next, Previous }`
    (`Clone, Copy, Debug, PartialEq, Eq`); `PlayPause` — переключение
    состояния, `Play`/`Pause` — идемпотентные команды системного виджета,
    `Stop` — остановка, `Next`/`Previous` — переход по правилам плейлиста;
  - `pub struct MediaSnapshot { title: String, artist: Option<String>,
    album: Option<String>, duration: Option<Duration>, position: Duration,
    playing: bool, can_next: bool, can_previous: bool }` (`Clone, Debug,
    PartialEq`); собирается из `AppState`;
  - `pub trait MediaBackend: Send { fn publish(&mut self, snapshot:
    &MediaSnapshot); fn actions(&mut self) -> Vec<MediaAction>; }`;
  - `MediaService` с `new(cc: &eframe::CreationContext<'_>) -> Self`,
    `poll(&mut self) -> Vec<MediaAction>`, `publish_if_changed(&mut self,
    snapshot: MediaSnapshot)`; на платформе без бэкенда (или при ошибке
    инициализации) сервис — no-op с `tracing::warn!`, приложение работает.
- Транспортные политики выносятся из `app/src/draw.rs` в
  `app/src/audio_client.rs` и переиспользуются кнопками и медиа-действиями:
  - `pub fn toggle_play(client: &mut AudioClient, state: &mut AppState)`
    (из `draw::toggle_play`) и `pub fn stop_playback(...)` (из `draw.rs`);
  - `pub fn play(client: &mut AudioClient, state: &mut AppState)` и
    `pub fn pause(...)`: `Play` возобновляет с паузы или загружает текущий /
    первый трек из `Stopped`, `Pause` останавливает только из `Playing`;
  - `pub fn skip_next(client: &mut AudioClient, state: &mut AppState) -> bool`
    и `pub fn skip_previous(...) -> bool`: выбирают трек по
    `Playlist::next_index`/`prev_index` и очереди `play_next`, вызывают
    `set_current` и `load_current`; при отсутствии трека возвращают `false`
    и ничего не меняют. `Command::Next/Prev` движку не используются — порядок
    знает приложение (`docs/03-architecture.md` §3).
- `MediaSnapshot` публикуется при смене текущего трека/состояния
  воспроизведения/доступности next/prev и раз в секунду при воспроизведении
  (позиция); сравнение с предыдущим снимком — в `MediaService`, чтобы UI не
  слал обновления каждый кадр.

### D5. M5-2: платформенные бэкенды и зависимости

- **Linux (MPRIS).** `zbus` blocking API в отдельном потоке; имя шины
  `org.mpris.MediaPlayer2.gladplayer`, путь `/org/mpris/MediaPlayer2`.
  Интерфейсы `org.mpris.MediaPlayer2` (`Identity = GladPlayer`, `CanQuit =
  false`, `CanRaise = false`, `HasTrackList = false`) и
  `org.mpris.MediaPlayer2.Player`: свойства `PlaybackStatus`
  (`Playing`/`Paused`/`Stopped`), `Metadata` (`xesam:title`, `xesam:artist`,
  `xesam:album`, `mpris:length`), `Position` (микросекунды), `CanPlay`,
  `CanPause`, `CanGoNext`, `CanGoPrevious`; методы `PlayPause`, `Play`,
  `Pause`, `Stop`, `Next`, `Previous` отображаются в одноимённые
  `MediaAction` и шлют их в канал UI (D4). MPRIS не требует `unsafe`;
  `zbus` уже в дереве, но становится прямой зависимостью `app` отдельным
  коммитом `build(app): add zbus`.
- **Windows (SMTC).** `windows` 0.61.3 (фичи `Media`, `Foundation`,
  `Win32_System_WinRT`, `Win32_Foundation`), `raw-window-handle` 0.6 для
  получения `HWND` из `CreationContext`/`eframe::Frame`; объект
  `ISystemMediaTransportControlsInterop` → `GetForWindow::<
  SystemMediaTransportControls>(hwnd)`. Включаем `IsEnabled`,
  `IsPlayEnabled`, `IsPauseEnabled`, `IsNextEnabled`, `IsPreviousEnabled`;
  подписка на `ButtonPressed` (Play/Pause/Next/Previous/Stop → одноимённый
  `MediaAction`);
  `DisplayUpdater` + `MusicProperties` для метаданных, `UpdateTimelineProperties`
  для длительности/позиции. Все `unsafe` — только в `app/src/media/windows.rs`
  с `// SAFETY:`.
- **macOS.** `MPRemoteCommandCenter::sharedCommandCenter()` + `block2`:
  обработчики `playCommand`, `pauseCommand`, `togglePlayPauseCommand`,
  `stopCommand`, `nextTrackCommand`, `previousTrackCommand` шлют `MediaAction`
  в канал;
  `MPNowPlayingInfoCenter::defaultCenter()` заполняет `nowPlayingInfo`
  (`MPMediaItemPropertyTitle`, `Artist`, `AlbumTitle`, `PlaybackDuration`,
  `MPNowPlayingInfoPropertyElapsedPlaybackTime`, `MPNowPlayingInfoPropertyPlaybackRate`).
  `unsafe` — только в `app/src/media/macos.rs` с `// SAFETY:`.
- Зависимости добавляются отдельными коммитами (`zbus`, `windows`,
  `raw-window-handle`, `objc2`, `objc2-foundation`, `block2`) с обоснованием
  в PR (INV-7); все уже присутствуют в `Cargo.lock` транзитивно, лицензии —
  MIT/Apache-2.0. ADR-0027 фиксирует выбор биндингов, смену линта
  `unsafe_code: forbid -> deny` и границы `unsafe`; при неодобрении
  владельца — запасной вариант с безопасной обёрткой (`souvlaki`).

### D6. M5-3: геометрия окон на физической пиксельной сетке

- В `app/src/layout.rs`:
  - `pub fn snap_pixels(value: f32, pixels_per_point: f32) -> f32` —
    `(value * pp).round() / pp`;
  - `pub fn round_up_pixels(value: f32, pixels_per_point: f32) -> f32` —
    `(value * pp).ceil() / pp` (для размеров окна);
  - `window_size(kind, geometry, pp)`, `stack_layout(area, pp)`,
    `positions(geometry, area, pp)`, `resize(window, edge, pointer, minimum,
    pp)` получают `pixels_per_point` и возвращают координаты/размеры,
    кратные физическому пикселю. `WindowGeometry::from_config` и формат
    `config.toml` не меняются (координаты по-прежнему логические пункты).
- Вызовы обновляются в `app/src/window.rs` (берётся
  `ctx.pixels_per_point()` в `declare_children`, `ensure_on_screen`),
  `app/src/draw.rs` (`resize_handles`, `about_position`), тесты
  `app/tests/layout.rs` — новые проверки при `pp = 1.25/1.5/2.0`:
  `(x * pp).fract() ≈ 0`, размер окна целый в физических пикселях, минимум
  не уменьшается. При `pp = 1.0` прежние тесты и координаты не меняются.
- `track_geometry` запоминает позицию/размер, округляя к сетке текущего
  `pp` (иначе дробные значения `outer_rect`/`inner_rect` пишутся в
  `config.toml` с плавающей точкой).

### D7. M5-3: Wayland

- Способность позиционирования определяется один раз при старте по
  `RawDisplayHandle`: `WindowPositions::Supported` для Windows/macOS/X11,
  `WindowPositions::Unsupported` для `Wayland`. Признак хранится в
  `AppState` (или в `PlayerApp` рядом с геометрией — поле, которое читают
  `declare_children`, `ensure_on_screen`, `track_geometry`).
- При `Wayland`: дочерним окнам не передаётся `.with_position(...)` и
  `OuterPosition`; `ensure_on_screen` ничего не двигает; `track_geometry` не
  сохраняет `x/y` (оставляет `None`), но сохраняет размер плейлиста;
  `about_position` возвращает `None` (окно «О программе» ставит
  композитор); разворачивание плейлиста меняет только `InnerSize`.
  Сохранённые `x/y` из старого конфига под Wayland игнорируются, но не
  стираются (при возврате на X11 останутся).
- Окна остаются frameless; перетаскивание за титул — `StartDrag`
  (`drag_window` в winit на Wayland работает). Сборка на Linux продолжает
  собираться с обеими фичами `x11` и `wayland`; Wayland не требует
  X11-фолбэка (`docs/07-platform.md` §2).
- `docs/02-ui-spec.md` §5 и `docs/07-platform.md` §6 уточняют: на Wayland
  позиции окон не применяются и не сохраняются; `docs/06-persistence.md` §3
  не меняется (пустые `x/y` допустимы).

### D8. M5-3: шрифты и «размытость»

- Ручной масштаб `ui_scale`/`USER_SCALE` не трогается (вне M5-3; если
  владелец захочет пользовательский масштаб — отдельная задача с ADR на
  формат конфига).
- Растр глифов у `epaint` уже целочисленный по физическим пикселям
  (`scale_in_pixels.round() as u32`), поэтому базовые размеры шрифтов
  (`TypeScale`) остаются как есть. В рамках M5-3 добавляются тесты, что при
  `pp = 1.25/1.5/2.0` чистые расчёты раскладки (отступы, размеры окна, шаг
  строк списка из `theme::size`) дают целые физические координаты/размеры
  без дрейфа между кадрами; виджеты рисуются без паник в контексте eframe
  при этих `pp` (`egui::RawInput` с `native_pixels_per_point`).
- Ручная проверка: Windows 125/150/200 % и Linux Wayland (GNOME/KDE)
  100/125/150/200 % — три окна, «О программе», текст не смазан, позиции
  целые, шрифты не меняют высоту между кадрами. Найденные дефекты
  исправляются в том же PR; если нужна правка `ui/theme.rs` — тесты
  `ui/tests/*` обновляются.

### D9. M5-4: иконка и `xtask package`

- Иконка приложения — один исходник в `packaging/assets/` (`icon.svg` или
  PNG 512×512), из него генерируются `icon.png` (окно/AppImage), `icon.ico`
  (Windows), `icon.icns` (macOS) и `icons/hicolor/*/apps/gladplayer.png`
  (`.deb`). Если владелец не даёт готовый файл — рисуется простой знак из
  палитры `ui::theme` (тёмный квадрат с глифом play), утверждается до кода
  M5-4. Иконка окна подключается через `ViewportBuilder::with_icon` (и для
  дочерних вьюпортов) — один PNG в `include_bytes!`.
- `xtask/src/package.rs`: команда `cargo run -p xtask -- package
  [--no-sign]`:
  - `windows`: вызывает `packaging/windows/package.ps1`;
  - `macos`: вызывает `packaging/macos/package.sh`;
  - `linux`: вызывает `packaging/linux/package.sh`;
  - печатает список полученных артефактов и их SHA256; без новых
    зависимостей. Тесты — на чистые функции (имена артефактов, выбор ОС,
    формат `SHA256SUMS`).
- Статический CRT Windows: `RUSTFLAGS=-C target-feature=+crt-static` в
  Windows-джобах CI и в `packaging/windows/package.ps1`; README перестаёт
  требовать Visual C++ Redistributable, `docs/07-platform.md` §2
  выполняется.

### D10. M5-4: артефакты и CI

| ОС | Артефакты | Инструменты в CI |
|---|---|---|
| Windows | `GladPlayer-<ver>-x64.msi`, `GladPlayer-<ver>-x64.zip` | WiX (`wix build`), `Compress-Archive`, `signtool` при секретах |
| macOS | `GladPlayer-<ver>-universal.dmg`, `.app` (arm64 + x86_64) | `cargo build --target aarch64-apple-darwin` + `x86_64-apple-darwin`, `lipo`, `iconutil`, `hdiutil`, `codesign` + `notarytool` + `stapler` при секретах |
| Linux | `GladPlayer-<ver>-x86_64.AppImage`, `gladplayer_<ver>_amd64.deb` | сборка в контейнере `ubuntu:20.04` (glibc 2.31), `linuxdeploy`/`appimagetool`, `dpkg-deb` |

- CI-джоб `package` (`.github/workflows/ci.yml`) — матрица `{windows,
  macos, ubuntu}` по тегу `v*` (и `workflow_dispatch` для проверки):
  собирает артефакты, генерирует один общий `SHA256SUMS` (через
  сводный джоб или `actions/upload-artifact`), прикладывает к черновику
  релиза (`softprops/action-gh-release` или `gh release upload`; выбор
  конкретного шага — на исполнителе, без смены стека приложения).
- Подпись/нотаризация — условные шаги: без секретов артефакт собирается и
  проверяется вручную (Gatekeeper обходится «Открыть»), но не
  нотаризуется; с секретами — обязательна. Секреты: `WINDOWS_CERT_PFX`
  (+ пароль), `APPLE_CERT_P12`, `APPLE_ID`/`APPLE_TEAM_ID`/
  `APPLE_APP_PASSWORD` (или ключ `notarytool`). Порог размера из
  `docs/07-platform.md` §3 (≤ 12 МБ сжатый артефакт) проверяется в скрипте
  и печатается в отчёте.
- `docs/07-platform.md` §3–§5, `docs/03-architecture.md` §1 и README
  обновляются под фактические скрипты и команды.

---

## 4. Файлы и крейты

| Файл | Что делает |
|---|---|
| `app/src/startup.rs` (новый) | `StartupProbe`, отчёт времени до первого кадра |
| `app/src/main.rs`, `app/src/window.rs` | старт `StartupProbe`, `MediaService`, `pp` в раскладке, Wayland-флаг |
| `app/src/media/mod.rs` (новый) | `MediaAction`, `MediaSnapshot`, `MediaBackend`, `MediaService` |
| `app/src/media/linux.rs`, `windows.rs`, `macos.rs` (новые) | MPRIS, SMTC, MPRemoteCommandCenter |
| `app/src/audio_client.rs`, `app/src/draw.rs` | `toggle_play`, `skip_next`, `skip_previous`; вызовы раскладки с `pp`; `WinPositions` |
| `app/src/state.rs` | флаг поддержки позиционирования (Wayland) и состояние медиа при необходимости |
| `app/src/layout.rs`, `app/tests/layout.rs` | привязка к физической пиксельной сетке, тесты pp 1.25/1.5/2 |
| `xtask/src/bench_start.rs`, `bench_report.rs`, `package.rs` (новые) | измерения старта/бенчмарков, упаковка |
| `xtask/src/lib.rs`, `xtask/src/main.rs` | регистрация команд `bench-start`, `bench-report`, `package` |
| `docs/08-quality.md`, `docs/00-product.md`, `docs/03-architecture.md`, `docs/07-platform.md`, `docs/02-ui-spec.md`, `docs/reports/2026-12-19-m5-budgets.md` | бюджеты, процедуры, отчёт |
| `docs/adr/0027-platform-media-controls.md` | зависимости медиа-бэкендов и узкий `unsafe` |
| `docs/adr/0028-*.md` (если нужен) | пересмотр бюджета RSS по итогам M5-1 |
| `packaging/assets/*`, `packaging/{windows,macos,linux}/*` | иконка, манифесты и скрипты упаковки |
| `.github/workflows/ci.yml` | bench-отчёт, package-матрица по тегу |
| `app/Cargo.toml`, `Cargo.toml`, `Cargo.lock` | платформенные зависимости, `unsafe_code = "deny"` после одобрения |

---

## 5. Открытые решения (утвердить)

1. **«Шесть метрик» M5-1 и RSS.** Считать ли целевыми метриками M5-1 шесть
   ресурсных строк `docs/00-product.md` (старт, RSS пустого/50k, CPU простоя/
   воспроизведения/с EQ) вдобавок к десяти бенчмаркам `08-quality`?
   Рекомендуется да. И что делать, если RSS снова окажется ~168 МБ против
   45 МБ (ADR-0010): искать и уменьшать в M5-1, или сразу готовить новый
   ADR с пересмотром порога по измеренному полу? (Рекомендуется: измерить,
   искать причину в разумных границах, а при отсутствии источника —
   ADR-0028 с новыми порогами и ссылкой на 0010.)
2. **Узкий `unsafe` для медиа-бэкендов.** Разрешить поменять линт
   `unsafe_code` с `forbid` на `deny` и разрешить `#[allow(unsafe_code)]`
   только в `app/src/media/{windows,macos}.rs` с `// SAFETY:` (INV-6) и
   ADR-0027? Рекомендуется да — это позволяет использовать официальные
   `windows`/`objc2` без новой тяжёлой обёртки. Альтернатива — безопасная
   обёртка `souvlaki` (новая зависимость, на Linux вероятно `libdbus`).
3. **Объём системного медиа-виджета.** Рекомендуется: PlayPause/Play/Pause/
   Stop/Next/Prev, метаданные (title/artist/album/duration), статус и
   позиция; без изменения громкости/перемотки из системного виджета. Если
   нужен `Seek` — добавить в D5.
4. **Иконка приложения.** Есть ли у владельца готовый `svg`/PNG, или
   нарисовать простой знак из палитры токенов (тёмный квадрат с глифом
   play) и утвердить до PR M5-4?
5. **Сертификаты подписи и нотаризации.** Есть ли Authenticode-сертификат и
   Apple Developer ID / учётные данные `notarytool` в секретах CI? До их
   появления рекомендуем: собирать артефакты, но подпись/нотаризацию делать
   условными шагами; релизный тег без секретов — неподписанный черновик с
   пометкой (или считать package-джоб падающим без секретов — на выбор).
6. **Архитектуры M5-4.** Рекомендуется: Windows/Linux x86_64 и macOS
   universal (arm64+x86_64); aarch64 Windows/Linux — позже (M6/backlog).
7. **Ручная проверка Wayland/HiDPI.** Нужна проверка владельца на реальном
   Linux Wayland (GNOME/KDE) и Windows 125/150/200 % — в этой среде
   (Windows без Wayland) она невозможна; CI покрывает только сборку и
   чистые тесты. Подтвердить, что это приемлемо.
