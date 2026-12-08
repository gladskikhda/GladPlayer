# Эталоны фикстур

Здесь лежат эталонные файлы для тестов декодирования: MP3, FLAC, OGG и AAC.
Энкодеров на чистом Rust для этих форматов нет, поэтому файлы собраны один раз
внешним `ffmpeg` и закоммичены в репозиторий.

WAV здесь не хранится: его генерирует код (`cargo run -p xtask -- fixtures`) —
запись WAV тривиальна, и расхождение с эталоном невозможно.

## Чем собрано

`ffmpeg 9.1` (Windows, сборка Gyan). Команды ниже воспроизводят файлы: тот же
фильтр `sine`, тот же кодек, те же параметры. Для MP3, FLAC и AAC это означает
побайтовое совпадение с закоммиченными файлами.

Для OGG побайтовое совпадение не гарантировано: контейнер Ogg содержит
случайный серийный номер потока, поэтому при пересборке SHA-256 файла отличается
от закоммиченного, хотя аудиопоток совпадает. Пересобирать OGG без нужды нельзя.

Все команды выполняются из корня репозитория:

```powershell
New-Item -ItemType Directory -Force audio/tests/fixtures/binaries
```

## MP3 (CBR)

```powershell
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=3:sample_rate=44100" -ac 2 -c:a libmp3lame -b:a 128k audio/tests/fixtures/binaries/tone_44100_stereo_128.mp3
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=3:sample_rate=44100" -ac 2 -c:a libmp3lame -b:a 192k audio/tests/fixtures/binaries/tone_44100_stereo_192.mp3
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=3:sample_rate=44100" -ac 2 -c:a libmp3lame -b:a 320k audio/tests/fixtures/binaries/tone_44100_stereo_320.mp3
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=2:sample_rate=44100" -ac 1 -c:a libmp3lame -b:a 128k audio/tests/fixtures/binaries/tone_44100_mono_128.mp3
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=1.5:sample_rate=48000" -ac 2 -c:a libmp3lame -b:a 128k audio/tests/fixtures/binaries/tone_48000_stereo_128.mp3
```

## FLAC

```powershell
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=3:sample_rate=44100" -ac 2 -c:a flac audio/tests/fixtures/binaries/tone_44100_stereo.flac
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=2:sample_rate=44100" -ac 1 -c:a flac audio/tests/fixtures/binaries/tone_44100_mono.flac
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=1.5:sample_rate=48000" -ac 2 -sample_fmt s32 -c:a flac audio/tests/fixtures/binaries/tone_48000_stereo24.flac
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=2.5:sample_rate=44100" -ac 2 -c:a flac audio/tests/fixtures/binaries/tone_44100_stereo_2s5.flac
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=1:sample_rate=48000" -ac 1 -c:a flac audio/tests/fixtures/binaries/tone_48000_mono.flac
```

## OGG (Vorbis)

```powershell
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=3:sample_rate=44100" -ac 2 -c:a libvorbis -b:a 128k audio/tests/fixtures/binaries/tone_44100_stereo.ogg
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=2:sample_rate=44100" -ac 1 -c:a libvorbis -b:a 128k audio/tests/fixtures/binaries/tone_44100_mono.ogg
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=1.5:sample_rate=48000" -ac 2 -c:a libvorbis -b:a 128k audio/tests/fixtures/binaries/tone_48000_stereo.ogg
```

Vorbis кодирует с переменным битрейтом: `-b:a 128k` — целевая величина, а
фактический битрейт зависит от сигнала. У файлов этого набора он заметно ниже
целевого: 33 632, 40 524 и 49 616 бит/с. Имя файла битрейт не обещает.

## AAC (ADTS, только битстрим)

```powershell
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=3:sample_rate=44100" -c:a aac -b:a 96k -f adts audio/tests/fixtures/binaries/aac-tone.aac
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=1000:duration=1.5:sample_rate=44100" -c:a aac -b:a 96k -f adts audio/tests/fixtures/binaries/aac-tone-short.aac
```

## Правила набора

- Имя файла — часть контракта: тест длительности (задача 12) читает ровно эти
  имена.
- Набор обязателен: отсутствующий файл — ошибка сборки набора, а не пропуск
  теста.
- Файлы не перегенерируются на каждый прогон: эталон меняется только вместе
  с командой выше, и тогда меняется и README.
