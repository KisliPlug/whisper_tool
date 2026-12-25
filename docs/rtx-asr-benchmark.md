# Сравнение моделей распознавания на RTX 5060 Ti

Замеры выполнены на ПК с AMD Ryzen 9 7950X3D и NVIDIA GeForce RTX 5060 Ti (16 311 MiB, драйвер 610.88). Python baseline использует Windows и действующий `config.yaml`. Rust CLI и его Python-адаптеры запускаются в Linux-контейнерах Docker Desktop / WSL2 на том же ПК, с четырьмя потоками CLI и шестью доступными vCPU.

## Корпус и метрики

- 40 RU и 40 EN клипов FLEURS dev, 5 клипов цифровой тишины и 5 клипов белого шума взяты из сохранённого baseline. Все модели получают одни и те же WAV, приведённые SoX к mono PCM16 16 кГц. WER — сумма расстояний Левенштейна между словами после нормализации, делённая на сумму слов эталона. В WER входят только 80 клипов FLEURS, 696 эталонных слов RU и 798 EN. [Корпус baseline](microphone-baseline.md#baseline-на-публичном-корпусе-5-декабря-2026)
- Команды и термины дополнены 22 синтетическими клипами из шаблона, eSpeak NG 1.51, 150 слов/мин, голоса `ru` и `en-us`. Ошибка термина — отсутствие его написания из эталона как непрерывной последовательности слов после той же нормализации. Например, `CUDA 12 runtime` не засчитывается за `CUDA runtime`. Эти результаты характеризуют конкретные синтетические пробы. Качество на живой речи и при переключении языка внутри реплики остаётся неизвестным. [Шаблон](microphone-manifest-template.jsonl)
- Во всех конфигурациях команды оценивает один `parse_command`. Успех требует совпадения действия и цели для 8 команд либо отсутствия разбора для 4 похожих фраз. Прогон вызывает только разборщик. F19 задаёт английский для двух Whisper и Qwen через Rust CLI и для Python через `command_language`. Parakeet сам выбирает язык. Для диктовки включено штатное автоопределение.
- p95 — 107-е значение в отсортированных 112 замерах одного резидентного процесса после трёх прогревочных запросов, без округления исходных значений. Таймер стартует при подаче готового WAV как приближение к моменту отпускания клавиши и останавливается при возврате текста. Входит чтение/декодирование WAV, распознавание и, где есть, JSONL IPC. Захват микрофона, системный хоткей, разбор команды после получения текста и вставка текста вне таймера.
- Холодная загрузка измеряется отдельно при первом создании модели и состояния в новом процессе с локальными весами. Кеш файловой системы не сбрасывался. Запуск оболочки, контейнера и получение весов вне замера загрузки.
- Для GPU фиксируется разница между пиком общей выделенной VRAM карты за прогон, включая загрузку, и медианой за две секунды до запуска. Замеры `nvidia-smi` через 100 мс на Windows-хосте включают фоновую нагрузку. Для Parakeet INT8 используется CPU-провайдер штатного адаптера, поэтому VRAM в таблице неприменима.

## Результаты

Меньше — лучше для WER, ошибок терминов, непустых ответов на тишину и шум, p95 и VRAM. В столбцах команд большее значение означает больше корректных разборов или отклонений. В графе «Неверная цель» учтены случаи, когда правильная команда на входе дала разбор с другой целью.

| Конфигурация | WER общий · RU · EN | Ошибки терминов | Команда и цель | Отклонены похожие фразы | Неверная цель | Тишина · шум с текстом | p95, мс | Холодная загрузка, с | Пик VRAM, Δ MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Python faster-whisper medium, CUDA FP16 | 13,25% · 16,67% · 10,28% | 7/14 | 3/8 | 4/4 | 1 | 0/5 · 0/5 | 1068 | 3,11 | 2907 |
| Rust whisper.cpp medium, CUDA | 5,29% · 6,47% · 4,26% | 7/14 | 3/8 | 4/4 | 1 | 0/5 · 5/5 | 1556 | 66,73 | 2432 |
| Rust whisper.cpp large-v3-turbo, CUDA | 4,89% · 5,46% · 4,39% | 6/14 | 4/8 | 4/4 | 0 | 0/5 · 5/5 | 922 | 15,27 | 2233 |
| Qwen3-ASR 0.6B, CUDA FP16 | 6,69% · 9,77% · 4,01% | 12/14 | 3/8 | 4/4 | 1 | 0/5 · 0/5 | 2509 | 25,67 | 2039 |
| Qwen3-ASR 1.7B, CUDA FP16 | 4,42% · 6,18% · 2,88% | 9/14 | 4/8 | 4/4 | 0 | 0/5 · 0/5 | 3637 | 51,92 | 4769 |
| Parakeet TDT 0.6B v3, CPU INT8 | 6,96% · 8,05% · 6,02% | 9/14 | 3/8 | 4/4 | 1 | 0/5 · 0/5 | 1670 | 8,20 | н/п |

При повторе Python medium WER, ошибки терминов и разборы совпали, p95 составил 1425 мс, холодная загрузка 3,90 с, пик VRAM +2941 MiB. Повторная загрузка Rust medium в новом контейнере перед одним WAV заняла 22,18 с. Кеш не сбрасывался, веса читались из примонтированной папки Windows. Эти повторы показывают разброс времени на работающем ПК.

Версии движков в замерах — faster-whisper 1.2.1, CTranslate2 4.8.1, PyAV 18.1.0, Python 3.13.15 на Windows. Rust использует `whisper-rs` 0.16.0 и `whisper-rs-sys` 0.15.0. Qwen использует `qwen-asr` 0.0.6, Transformers 4.57.6 и PyTorch 2.8.0+cu128. Parakeet использует `sherpa-onnx` 2.0.3.

## Выбор

**Rust whisper.cpp large-v3-turbo на CUDA** — выбор для интерактивной диктовки. У Turbo минимальный p95 (922 мс), меньше всего ошибок терминов (6/14) и минимальный WER на RU (5,46%). Qwen 1.7B сделал на семь словесных ошибок меньше на всей выборке (66 против 73), главным образом за счёт английского, и вернул пустой текст на всём белом шуме. У него p95 3637 мс и пик +4769 MiB. У Turbo пик +2233 MiB, а на каждом из пяти шумовых клипов появился текст.

Turbo и Qwen 1.7B правильно разобрали четыре английские команды и отклонили все четыре похожие фразы. Все шесть конфигураций пропустили четыре команды с русскими алиасами или ошиблись при их разборе. Эти данные поддерживают выбор модели для диктовки. Для решения об исполнении голосовых команд нужна проверка на реальной речи.

## Новый замер

`whisper-measure` считает те же показатели. Без программы после `--` он измеряет [установленную программу](../README.md#installation-windows) с её `config.yaml`. Программа после `--` получает по строке JSON с полями `wav` и `mode` на каждый клип и отвечает строкой с полем `text`. Для `prepare` нужны SoX и eSpeak NG. [Корпус и отчёт](microphone-baseline.md#прогон)

```powershell
$public = '<каталог FLEURS с manifest.jsonl>'
$bench = '<каталог прогона>'
cargo build --release -p tool-measure
$measure = 'target\release\whisper-measure.exe'
& $measure prepare "$public\manifest.jsonl" docs\microphone-manifest-template.jsonl "$bench\corpus"
& $measure run "$bench\corpus\manifest.jsonl" "$bench\application.json"
& $measure run "$bench\corpus\manifest.jsonl" "$bench\other.json" -- '<другая программа>' '<её параметры>'
```

## Подготовка замеров из таблицы

Таблицу дали инструменты на Python и первая программа на Rust из каталога `rust-whisper`. В этот репозиторий они не вошли. Дальше до конца документа записано, как замер был сделан тогда. Повторить эти команды здесь нельзя: каталогов `rust-whisper` и `tools` и тестов, которые в них названы, нет. Новый замер описан выше.

Используйте оригинальные веса GGML и закреплённые версии Qwen и Parakeet. SHA-1 `medium` — `fd9727b6e1217c2f614f9b698455c4ffd82463b4`, `large-v3-turbo` — `4af2b29d7ec73d781377bfd1758ca957a807e941`. Для Python medium использован снимок Systran `08e178d48790749d25932bbc082711ddcfdfbc4f`. SHA-256 `config.yaml` — `c36ee113dad5a0479d225b06327ce6396a70e7e9689158d061b43623748ac5c4`. Версии весов Qwen и Parakeet записаны в `rust-whisper/BENCHMARK-ADAPTERS.md`, весов GGML — в `rust-whisper/BENCHMARK.md`.

Из PowerShell на тестовой машине задайте корень исходников и отдельный каталог данных. Поместите оба GGML-файла в `$bench`, сохранённые веса Qwen и Parakeet в `$adapters`. В `$adapters/target/release` нужен CPU CLI. Три образа собираются из `tools/docker`. `whisper-bench-255ec827` содержит Rust 1.98.1, Python 3.11, SoX, eSpeak NG и окружение `/opt/asr` с Qwen и Parakeet на CPU. `whisper-cuda-3062ed89` добавляет к CUDA 12.8.1 тот же Rust. `whisper-qwen-cuda-3062ed89` ставит CUDA-сборку PyTorch поверх первого образа, поэтому собирается после него. Сборка CPU CLI описана в `rust-whisper/BENCHMARK-ADAPTERS.md`.

```powershell
$src = (Get-Location).Path
$bench = '<каталог прогона>'
$adapters = '<каталог адаптеров и весов>'
$public = '<каталог FLEURS с manifest.jsonl>'
$python = '<каталог окружения>/Scripts/python.exe'
$cpuImage = 'whisper-bench-255ec827'
$cudaImage = 'whisper-cuda-3062ed89'
$qwenImage = 'whisper-qwen-cuda-3062ed89'
New-Item -ItemType Directory -Force "$bench/reports"
$images = @{ $cpuImage = 'whisper-bench'; $cudaImage = 'whisper-cuda'; $qwenImage = 'whisper-qwen-cuda' }
foreach ($image in $cpuImage, $cudaImage, $qwenImage) {
    docker build -t $image -f "$src/tools/docker/$($images[$image]).Dockerfile" "$src/tools/docker"
    if ($LASTEXITCODE -ne 0) { throw "Ошибка сборки $image" }
}
docker run --rm --gpus all --cpus 6 `
    --mount "type=bind,source=$src,target=/src,readonly" `
    --mount "type=bind,source=$bench,target=/bench" `
    --mount type=volume,source=whisper-cuda-build-3062ed89,target=/build `
    -w /src -e CARGO_TARGET_DIR=/build/target -e WHISPER_DONT_GENERATE_BINDINGS=1 `
    -e CMAKE_CUDA_ARCHITECTURES=120 -e CMAKE_BUILD_PARALLEL_LEVEL=6 $cudaImage `
    bash -lc 'export PATH=/usr/local/cargo/bin:$PATH; cargo test --manifest-path rust-whisper/Cargo.toml --release --locked --features cuda --lib --test cli -j 6 && cargo build --manifest-path rust-whisper/Cargo.toml --release --locked --features cuda -j 6 && mkdir -p /bench/cuda-target/release && cp /build/target/release/whisper-tool-cli /bench/cuda-target/release/'
docker run --rm --network none --mount "type=bind,source=$src,target=/src,readonly" `
    --mount "type=bind,source=$bench,target=/bench" `
    --mount "type=bind,source=$public,target=/fleurs,readonly" -w /src $cpuImage `
    python -B -m tools.rtx_asr_benchmark prepare /fleurs/manifest.jsonl `
    docs/microphone-manifest-template.jsonl /bench/corpus
```

В контрольном прогоне SoX 14.4.2 дважды подготовил корпус с одинаковым SHA-256 манифеста `5108613bf0a74a4851a7b3478fd1fa9cc820b2d44295dc2faf085cd2da542d6b`. SHA-256 списка хешей 112 WAV — `1a2ee906ffb0e683b734065d24b8a8c4f865863f2e2cc2a8874731c6cf3d1878`. Для списка файлы отсортированы по пути, SHA-256 записан строчными буквами, разделитель LF, после последней строки LF отсутствует.

Все контейнеры распознавания запускаются без сети и читают WAV и модели по локальным путям.

## Прогон замеров из таблицы

Из того же PowerShell запускайте конфигурации последовательно. Каждый запуск пишет подробный JSON, рядом с ним отдельные журналы VRAM и stderr.

```powershell
$env:HF_HUB_OFFLINE = '1'
& $python -B -m tools.sample_asr_vram "$bench/reports/python-medium.vram.json" `
    $python -B -m tools.rtx_asr_benchmark run "$bench/corpus/manifest.jsonl" `
    "$bench/reports/python-medium.json"

$mounts = @(
    '--mount', "type=bind,source=$src,target=/src,readonly",
    '--mount', "type=bind,source=$bench,target=/bench",
    '--mount', "type=bind,source=$adapters,target=/prior,readonly"
)
function Run-AsrGpu($label, $image, $binary, $model, $weights) {
    & $python -B -m tools.sample_asr_vram "$bench/reports/$label.vram.json" `
        docker run --rm --gpus all --network none @mounts -w /src $image `
        python3 -B -m tools.rtx_asr_benchmark run /bench/corpus/manifest.jsonl `
        "/bench/reports/$label.json" --cli $binary --model $model --model-file $weights `
        --python /opt/asr/bin/python --device cuda --threads 4 --batch
    if ($LASTEXITCODE -ne 0) { throw "Ошибка прогона $label" }
}
$cudaCli = '/bench/cuda-target/release/whisper-tool-cli'
$cpuCli = '/prior/target/release/whisper-tool-cli'
Run-AsrGpu 'rust-medium' $cudaImage $cudaCli medium /bench/ggml-medium.bin
Run-AsrGpu 'rust-turbo' $cudaImage $cudaCli large-v3-turbo /bench/ggml-large-v3-turbo.bin
Run-AsrGpu 'qwen-small' $qwenImage $cpuCli qwen3-asr-0.6b /prior/Qwen3-ASR-0.6B
Run-AsrGpu 'qwen-large' $qwenImage $cpuCli qwen3-asr-1.7b /prior/Qwen3-ASR-1.7B
docker run --rm --network none @mounts -w /src $cpuImage `
    python -B -m tools.rtx_asr_benchmark run /bench/corpus/manifest.jsonl `
    /bench/reports/parakeet.json --cli $cpuCli --model parakeet-tdt-0.6b-v3 `
    --model-file /prior/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8 --device cpu --threads 4 --batch
```

Проверка оценивания из окружения с зависимостями приложения и pytest:

```powershell
python -B -m pytest -p no:cacheprovider -q tests/test_rtx_asr_benchmark.py tests/test_microphone_baseline.py
```
