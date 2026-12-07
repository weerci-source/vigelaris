# Состояние реализации

Дата проверки — 7 декабря 2026 года.

## План первого рубежа

1. Инвентаризировать среду и сверить документацию Tauri и C300.
2. Адаптировать правила ошибок и UI, зафиксировать решения.
3. Собрать доменную модель, mock-адаптер, прикладной реестр и Axum API. Проверить маршруты без сетевого слушателя.
4. Реализовать Svelte 5, связать с HTTP и проверить контракты, темы и сборку.
5. Собрать Tauri, настроить задачи и отладку VS Code, сверить результат с этапами 0–2.

## Среда

- MX Linux 25.3 Xfce x86_64 по `/etc/mx-version`, база Debian 13.8 по `/etc/os-release`. Rust 1.98.1, Cargo 1.98.1, Git 2.47.3, Node 20.20.2, npm 10.8.2, VS Code 1.149.0. Доступны rustfmt, Clippy, rust-analyzer, компиляторы C и Clang.
- GTK 3.24.49, WebKitGTK и JavaScriptCore 2.54.3, libsoup 3.6.5, Ayatana AppIndicator 0.5.94, librsvg 2.60.0, OpenSSL 3.5.10. GStreamer runtime 1.26.2 и плагины установлены. `pkg-config gstreamer-1.0` и `gst-launch-1.0` недоступны. [Требования Tauri для Linux](https://v2.tauri.app/start/prerequisites/#linux).
- `ffmpeg` и `go2rtc` отсутствуют в `PATH`. Наличие Rust targets Windows и Android фиксирует доступность стандартной библиотеки этих целей, проверка SDK и платформенных сборок предстоит.
- Xiaomi указывает XMC01 и 2304×1296. go2rtc относит `xiaomi.camera.c01a01` с транспортом CS2 к поддерживаемым устройствам, оставляет поле кодека для этой строки пустым и описывает интернет-зависимость получения ключей при каждом подключении. Совместимость с экземплярами владельца, фактический кодек и автономность требуют эксперимента. В трекере Thingino обсуждается Secure Boot XMC01. [Спецификация Xiaomi](https://www.mi.com/global/product/xiaomi-smart-camera-c300/specs/) · [Таблица камер go2rtc](https://go2rtc.org/internal/xiaomi/DEVICES.html#supported) · [Модуль Xiaomi go2rtc](https://go2rtc.org/internal/xiaomi/) · [Thingino #1271](https://github.com/themactep/thingino-firmware/issues/1271) · [OpenIPC](https://github.com/OpenIPC)

## Реализовано

- Этапы 0–1. Инвентаризация, сверка документации, адаптация правил ошибок и UI, документы о Fluent Design, интерфейсе и решениях. Оба исходника ExprodesR сохранены.
- Этап 2. Rust workspace с моделями, портом статусов, прикладным реестром, mock-адаптером и сервером Axum. Маршруты `GET/POST /api/v1/cameras` и `DELETE /api/v1/cameras/{id}` работают с реестром в памяти. HTTP-ответы используют общий контракт, а диагностический контекст остаётся в серверном логе.
- Общий Svelte 5 клиент для веба и Tauri. Мониторинг с раскладками Auto, 1, 4, 9 и 16 и пагинацией. Добавление и удаление mock-камер, ошибки форм, общий центр текущих ошибок, темы «Системная», «Светлая» и «Тёмная», словари ru/en. Видео отмечено как заглушка.
- Инструкции запуска, lockfiles, задачи VS Code для разработчика и конфигурации CodeLLDB и Firefox. Серверный процесс запускается отдельно от оболочки. Использованы Axum 0.8.9, Tokio 1.54.1, Tauri 2.12.5 / CLI 2.12.4, Svelte 5.57.3, Vite 8.3.8 и TypeScript 6.0.3.

## Выполненные проверки

| Команда | Результат |
| --- | --- |
| `cargo fmt --all --check` | Форматирование соответствует rustfmt |
| `cargo check --workspace --locked --offline` | Workspace, включая Tauri, проверен |
| `cargo test --workspace --locked --offline` | 7 тестов прошли. Axum router проверен в процессе, включая реестр 4 → 5 → 0, изоляцию состояния offline, CORS, валидацию и безопасные ошибки |
| `cargo clippy --workspace --locked --offline --all-targets -- -D warnings` | Пройдено |
| `npm --prefix client ci --offline --no-audit --no-fund --cache /tmp/vigelaris-npm-cache` | Установка по lockfile из временной копии npm-кэша |
| `npm --prefix client run check` | 0 ошибок, 0 предупреждений |
| `npm --prefix client test` | 6 сценариев прошли. Общие JSON fixtures проверяют согласованность Rust и TypeScript. Дополнительно проверены HTTP 500, offline, timeout, отмена и безопасный перевод |
| `npm --prefix client run build` | Собран `client/dist` |
| `CARGO_NET_OFFLINE=true npm --prefix client run tauri -- build --debug --no-bundle -- --locked` | Собран Linux ELF `target/debug/vigelaris-tauri` со встроенным клиентом |
| `npm --prefix client run tauri -- info` | Проверены локальные зависимости Tauri. Запрос актуальных версий через реестр завершился ошибкой DNS |
| Проверка JSON в `.vscode/` | Четыре файла читаются стандартным JSON-парсером, ссылки на задачи разрешаются |
| Расчёт контраста по CSS-токенам | Проверенные текстовые пары ≥ 4,5:1, границы контролов и индикаторы фокуса ≥ 3:1 в обеих темах |

Локальные слушатели при проверках не запускались. Smoke-test окна Tauri завершился на инициализации GTK, поскольку X11-дисплей недоступен из среды исполнения. Изолированный Firefox headless завершился с SIGSEGV до получения результатов. Поэтому сквозное взаимодействие браузера и WebView с запущенным API, клавиатура и screen reader в реальном окне, визуальный QA и запуск через GUI VS Code остаются непроверенными.

## Этап 3. Синтетическая часть

Добавлен локальный стенд в `tools/media-spike/` и отдельная задача VS Code «Проверить синтетическое видео». Стенд использует GStreamer через Python GI за пределами Rust workspace. Результаты прогона и протокол проверки C300 описаны в [media-spike.md](media-spike.md).

| Команда | Результат |
| --- | --- |
| `/usr/bin/python3 -B tools/media-spike/run.py` | 640×360, 3 с на источник, H.264 и H.265. Исправные источники дали по 45 кадров |
| `time /usr/bin/python3 -B tools/media-spike/run.py --size 2304 1296 --seconds 3` | Исправные источники дали по 45 кадров, весь запуск занял 25,6 с |
| `time /usr/bin/python3 -B tools/media-spike/run.py --seconds 15` | 640×360, по 225 кадров у исправных источников, весь запуск занял 91,2 с |
| `/usr/bin/python3 -B tools/media-spike/run.py --size 641 360` | Нечётная ширина отклонена с кодом 2 |
| `/usr/bin/python3 -B tools/media-spike/webview.py /tmp/vigelaris-media-pnb7am_5` | GUI-проба остановилась на недоступном графическом сеансе |
| `cargo fmt --all --check`, `cargo test --workspace --locked --offline`, `npm --prefix client test` | 7 тестов Rust и 6 тестов клиента прошли повторно |

Во всех запусках стенда три соседних источника завершили запись при отказе четвёртого. Все готовые MP4 повторно декодированы со сверкой числа кадров и монотонности PTS. Изменения системных настроек, сетевые слушатели и обращения к камерам для синтетической части не потребовались.

## Следующий этап и блокеры

- Этап 3, физические C300 — **BLOCKED** до отдельного разрешения и доступа к конкретным устройствам. Проверить аппаратную ревизию, прошивку, авторизацию, автономность, транспорт, кодеки и реальные потоки. Исследование начинают с одного устройства.
- На доступном desktop проверить запуск через VS Code и воспроизведение синтетических образцов в графическом браузере и WebKitGTK. Для Tauri также проверить сквозной playback через выбранный медиатранспорт. Windows, Android и iOS ещё не проходили сборку и smoke-test.
- LAN, pairing, запись, SQLite, архив, установка службы и постоянный ID мобильного приложения остаются открытыми задачами.
