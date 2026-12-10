# 06. Хранение состояния

## 1. Каталоги

| ОС | Конфиг | Кэш | Логи |
|---|---|---|---|
| Windows | `%APPDATA%\Slate\` | `%LOCALAPPDATA%\Slate\cache\` | `%APPDATA%\Slate\logs\` |
| macOS | `~/Library/Application Support/Slate/` | `~/Library/Caches/Slate/` | `…/Application Support/Slate/logs/` |
| Linux | `$XDG_CONFIG_HOME/slate/` | `$XDG_CACHE_HOME/slate/` | `…/slate/logs/` |

Пути — через `directories`; никаких «путей рядом с бинарником». Portable-режим — файл
`portable.marker` рядом с исполняемым: тогда всё пишется в `./data/`.

## 2. Файлы

| Файл | Формат | Содержимое |
|---|---|---|
| `config.toml` | TOML | настройки (тема, язык, плотность, ресемплер, устройства), геометрия окон (`[windows.*]`) |
| `session.json` | JSON | состояние между запусками: плейлист, позиция |
| `eq_presets.json` | JSON | пользовательские пресеты эквалайзера |
| `logs/slate.log` | текст | ротация 5 МБ × 3 |

Почему разные форматы: `config.toml` пользователь может править руками и коммитить в dotfiles —
там важны комментарии; `session.json` пишется целиком и часто, комментировать нечего,
а JSON быстрее парсить (и не жалко перезаписать при падении).

## 3. Схема `config.toml`

```toml
schema_version = 2

[ui]
theme = "system"          # system | dark | light
language = "ru"           # ru | en
density = "cozy"          # dense | cozy | comfortable
show_eq = true
show_playlist = true

[playback]
volume = 0.68
shuffle = false
repeat = "all"            # off | all | one
resampler = "quality"     # quality | fast
gapless = true

[audio]
device = ""               # пусто — системное устройство по умолчанию
buffer_frames = 512
exclusive = false

[playlist]
row_height = 28

[windows.player]
x = 1180
y = 640

[windows.playlist]
x = 1180
y = 818
w = 420
h = 292
```

## 4. Схема `session.json`

```json
{
  "schema_version": 2,
  "playlist": {
    "current": 41,
    "position_ms": 102940,
    "order": [0, 1, 2],
    "items": [
      { "path": "/music/DS/Alchemy/01.flac", "title": "Private Investigations", "duration_ms": 406000 }
    ]
  },
  "eq": { "enabled": true, "preamp": 0.0, "bands": [-1, 3, 5.5, 4, 1, -1.5, 1.5, 4.5, 6, 2.5], "preset": "Rock" }
}
```

Ограничения: не более 100 000 элементов, файл > 32 МБ не читается (считается повреждённым,
переименовывается в `session.json.bak` и создаётся пустое состояние).

## 5. Запись

- Атомарно: писать в `<file>.tmp` в том же каталоге, `fsync`, затем `rename`.
- `session.json` — при выходе, при смене трека и раз в 30 с при активном воспроизведении.
  Не чаще 1 раза в 2 с (throttle). Плейлист пишется и при изменении его состава или
  порядка: иначе добавленные файлы пропали бы после аварийного завершения.
- `config.toml` — сразу при изменении настройки.
- При ошибке записи: лог `warn` + однократный баннер «Не удалось сохранить состояние»
  цветом `accentAttention`. Приложение продолжает работать.

## 6. Миграции

- `schema_version` есть в обоих файлах. Миграции — чистые функции `fn(Value) -> Result<Value>`,
  применяемые последовательно `v_n → v_{n+1}`.
- Файл более новой версии, чем понимает бинарь: не читаем, показываем диалог
  «Файл настроек создан более новой версией» с выбором «Сбросить / Выход».
- Перед миграцией — копия `<file>.v{n}.bak`, хранится один шаг назад.
- Миграция обязана иметь тест с реальным старым файлом из `store/tests/fixtures/`.

## 7. Что не сохраняется

- Позиции окон при закрытии через завершение работы ОС (только `WM_CLOSE` / `Cmd+Q`).
- История поиска, история громкости, счётчики прослушиваний.
- Ничего, что позволяет восстановить содержимое библиотеки пользователя вне его машины.

## 8. Сброс

Пункт меню «Сбросить настройки» удаляет `config.toml` и `session.json` после подтверждения,
не трогая `eq_presets.json`. Отдельный пункт «Удалить всё» чистит каталог целиком.
