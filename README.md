# Vigelaris

Локальная система видеонаблюдения. Первый рубеж — общий клиент Svelte 5 в стиле Avalonia Fluent, оболочка Tauri 2 и отдельный сервер Rust + Axum. Начальный реестр содержит четыре mock-камеры с разными состояниями. Можно менять раскладку, добавлять и удалять камеры, переключать язык и тему. Реестр хранится в памяти процесса. После перезапуска сервера восстанавливаются демонстрационные данные.

## Быстрый старт

Из корня репозитория установи зависимости клиента и запусти сервер в отдельном терминале.

```bash
npm --prefix client ci
cargo run --locked -p vigelaris-server
```

Сервер слушает `127.0.0.1:4317`. Отдельно запусти один из клиентов.

| Клиент | Команда |
| --- | --- |
| Веб с горячей перезагрузкой | `npm --prefix client run dev` |
| Веб из собранных файлов | `npm --prefix client run build`, затем `npm --prefix client run preview` |
| Tauri с горячей перезагрузкой | `npm --prefix client run tauri -- dev -- --locked` |

Веб доступен на `http://127.0.0.1:1420/`. Команда Tauri сама запускает Vite на том же адресе. Для одновременной проверки веба и Tauri можно открыть этот URL в браузере после запуска Tauri. Закрытие клиентов оставляет отдельно запущенный сервер в работе. Сервер останавливается через Ctrl+C в его терминале.

Для сборки исполняемого desktop-файла со встроенным фронтендом выполни `npm --prefix client run tauri -- build --debug --no-bundle -- --locked`. На Linux результат находится в `target/debug/vigelaris-tauri`. Сервер запускается отдельно и в этом режиме.

Проверенная среда — MX Linux 25.3 x86_64, Rust 1.98.1, Node 20.20.2, npm 10.8.2 и WebKitGTK 2.54.3. Сборка API и веб-клиента использует Rust и Node без WebKitGTK. Для нативной сборки нужны платформенные библиотеки. [Системные требования Tauri](https://v2.tauri.app/start/prerequisites/).

## VS Code

Открой корень проекта. В меню **Tasks → Run Task** доступны отдельные задачи **Vigelaris · Запустить mock-сервер**, **Запустить web-клиент**, **Запустить Tauri** и **Все тесты**. Последняя также доступна через **Tasks → Run Test Task**. Для отладки выбери конфигурацию Rust mock-сервера или Tauri с CodeLLDB либо Svelte в Firefox для клиентских точек останова. Рекомендуемые расширения указаны в `.vscode/extensions.json`. Rust Analyzer предоставляет команды Cargo Test для тестовых функций.

## Проверки

```bash
cargo fmt --all --check
cargo check --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
npm --prefix client run check
npm --prefix client test
npm --prefix client run build
cargo check --workspace --locked
```

Последняя команда включает Tauri и требует системных библиотек. Тесты Axum и клиентского контракта обходятся без сетевого слушателя. В локальной сети интерфейс и API пока недоступны. Медиа, архив и запись запланированы на следующие этапы. Прямоугольники в мониторинге подписаны как заглушки просмотра.

## Синтетическое видео

Задача VS Code **Проверить синтетическое видео** или команда `python3 -B tools/media-spike/run.py` проверяет декодирование и запись H.264/H.265. Она использует локальный GStreamer и сохраняет образцы MP4 во временный каталог. Инструкции для отдельной пробы HTML video и протокол проверки C300 приведены в [отчёте этапа 3](docs/media-spike.md).

## Документация

- [Архитектура и этапы](docs/architecture.md)
- [Фактическое состояние и проверки](docs/implementation-status.md)
- [Архитектурные решения](docs/decisions.md)
- [Контракт ошибок](docs/error-handling.md)
- [UI Kit](docs/ui-kit.md), [Fluent Design](docs/fluent-design.md) и [интерфейс](docs/interface.md)
