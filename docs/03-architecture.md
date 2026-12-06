# 03. Архитектура

## 1. Крейты

```
slate/
├── Cargo.toml            # workspace
├── app/                  # бинарь: окна, event loop, диспетчеризация
├── ui/                   # отрисовка, тема, виджеты, иконки
├── audio/                # движок: декодер, ресемплер, EQ, вывод
├── library/              # плейлист, метаданные, поиск, M3U
├── store/                # конфиг, состояние сессии, миграции
└── xtask/                # служебные команды: bench, lint-tokens, package
```

Зависимости строго в одну сторону: `app → ui → library → store`, `app → audio`,
`audio → store` (только чтение настроек). Обратных рёбер нет. `ui` не знает про `cpal`,
`audio` не знает про `egui`.

## 2. Потоки

```
        ┌──────────────── main (UI) ────────────────┐
        │  winit event loop + egui update/draw        │
        │  владеет AppState, отдаёт команды в audio   │
        └───────┬───────────────────────▲─────────────┘
                │ Command (SPSC, bounded)│ Event (SPSC, bounded)
                ▼                        │
        ┌──────────── decoder thread ────┴─────────────┐
        │  symphonia → f32 → resample → ring buffer    │
        └───────┬──────────────────────────────────────┘
                │ lock-free ring (rtrb, capacity = 4096 frames)
                │ + pre-roll ring (rtrb, capacity = 4096 frames)
                ▼
        ┌──────────── audio callback (RT) ─────────────┐
        │  pull frames, EQ, volume, метрики → device    │
        └───────────────────────────────────────────────┘

        ┌──── io pool (rayon, 2 потока) ────┐
        │  чтение тегов, скан папок, M3U     │
        └────────────────────────────────────┘
```

- **main** — единственный, кто трогает `egui` и окна. Никакого блокирующего I/O.
- **decoder** — один поток на воспроизведение. Декодирует вперёд, пока ring не полон,
  спит на condvar. Именно он сообщает позицию и границы трека.
- **callback** — вызывается драйвером, бюджет 5.6 мс при 512 сэмплах/44.1 кГц. Ничего,
  кроме чтения из ring, DSP и записи в буфер устройства.
- **io pool** — rayon с 2 потоками: теги, размеры, кэш. Результаты возвращаются через
  `crossbeam_channel::Sender<Event>`.

## 3. Обмен

```rust
// app → audio, через rtrb::Producer<Command>
pub enum Command {
    Load { source: TrackSource, position: Duration },
    /// Подготовить следующий трек (pre-roll). Текущий не прерывается.
    Prefetch { source: TrackSource },
    Play, Pause, Stop,
    Seek { position: Duration },
    SetVolume(f32),          // 0.0..=1.0
    SetEq { enabled: bool, bands: EqBands },
    Next, Prev,
    SetOutput { device: Option<String> },
}

// audio → app, через crossbeam bounded(256), try_send, при переполнении — drop самых старых
pub enum Event {
    Position(Duration),      // 20 Гц
    StateChanged(Transport),
    TrackEnded { reason: EndReason },
    Loaded { duration: Option<Duration>, sample_rate: u32, channels: u8, codec: &'static str },
    Underrun { count: u64 },
    DeviceLost,
    Error(AudioError),
}
```

Правила: `Command` — `Copy` там, где это возможно; `Event` — без больших буферов.
Аудио-поток никогда не ждёт ответа от UI. Если UI умер — движок останавливается по `Drop`.

## 4. Владение состоянием

- `AppState` живёт в `app`, доступен по `&mut` из обработчиков событий winit.
- UI читает срез `&AppState` — передаётся в `ui::draw(ctx, state)`; никаких глобальных синглтонов.
- Изменения, влияющие на звук, не применяются в `AppState` напрямую: сначала `Command`,
  затем подтверждение через `Event`. UI показывает оптимистичное значение только для
  громкости и позиции (они не могут «не получиться»), для остального — фактическое.
- Позиция проигрывания: авторитет у движка (`Event::Position`, 20 Гц), UI между событиями
  экстраполирует по `Instant` для плавного таймкода. Дрейф > 150 мс — коррекция скачком.

## 5. Конкурентность и запреты

| Нельзя | Почему | Как правильно |
|---|---|---|
| `Mutex` в аудио-колбэке | приоритетная инверсия, щелчки | атомики + lock-free ring |
| аллокация в колбэке | непредсказуемая задержка | всё выделяется заранее, при `Load` |
| `dlopen` в колбэке | блокировка | устройства открываются в отдельном потоке |
| `egui::Context` из воркеров | не потокобезопасен | только события, только main |
| блокирующий `recv` в main | заморозка окна | `try_recv` в цикле + `ControlFlow::WaitUntil` |

## 6. Цикл кадра

```
event loop (winit)
  → about_to_wait: забрать все Event из канала, применить к AppState
  → egui::Context::run(сохранить только изменённые окна)
  → для каждого видимого окна: ui::draw(state)
  → submit → wgpu/glow отрисовка
  → ControlFlow::WaitUntil(следующий тик: 33 мс если играем, иначе Wait)
```

Ресайз и перемещение окна не должны будить аудио-поток. Спектр считается в decoder-потоке
по уже декодированным сэмплам и приходит как `Event::Spectrum([f32; 48])` с частотой 30 Гц —
UI не считает FFT.

## 7. Ошибки

- Каждый крейт объявляет свой `Error` (`thiserror`), в `app` — `anyhow` на границе.
- Ошибка в аудио-пути не валит приложение: `Event::Error` → статус-бар + `accentAttention`.
- Паника в рабочем потоке: `std::panic::catch_unwind` в decoder, восстановление
  в состояние `Stopped` с сообщением; паника в колбэке невозможна по построению (нет `unwrap`).
- Логирование: `tracing-appender` в файл `<config>/logs/slate.log`, ротация по 5 МБ, хранить 3.

## 8. Точки расширения (заложить сейчас, не реализовывать)

- `audio::OutputBackend` — трейт с реализациями `Cpal` (MVP) и, при необходимости, `WasapiExclusive`.
- `ui::theme::Palette` — уже параметр, а не константы: это делает возможной тему «высокий контраст»
  без переписывания виджетов.
- `library::TagReader` — трейт: `lofty` сейчас, свой парсер позже, если понадобится скорость.
- Кроссфейд и ReplayGain — в DSP-цепочке оставлен слот `PostProcess`, реализации нет.
