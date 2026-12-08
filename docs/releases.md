# Настольные сборки Vigelaris

Настольное приложение включает Svelte и локальный Axum API в одном исполняемом файле. В режиме разработки Vite и сервер запускаются раздельно. Собранное приложение использует адрес `127.0.0.1:4318`, чтобы его можно было открыть во время разработки. При выходе из приложения локальный API завершается вместе с ним.

## MX Linux 25 x86-64

```bash
npm --prefix client ci
npm --prefix client run tauri -- build --bundles deb -- --locked
```

Пакет появляется в `target/release/bundle/deb/`. Он использует системный WebKitGTK 4.1. Иконка встраивается в окно и поставляется вместе с файлом запуска для меню приложений.

## Windows x64

На Windows с Rust MSVC и Visual Studio Build Tools выполни команды из корня проекта. [Подготовка Windows для Tauri](https://v2.tauri.app/start/prerequisites/#windows)

```powershell
npm --prefix client ci
npm --prefix client run tauri -- build --bundles nsis -- --locked
```

Установщик NSIS использует системный WebView2 и при его отсутствии скачивает установщик Microsoft. Так в релиз не попадает отдельный движок браузера. [Форматы установщиков и WebView2](https://v2.tauri.app/distribute/windows-installer/)

## Настройка камер

При запуске без профиля приложение показывает четыре подписанные макетные камеры. Для живого просмотра задай `VIGELARIS_LIVE_CAMERAS` или создай `cameras.json` в каталоге конфигурации приложения.

- MX Linux — `${XDG_CONFIG_HOME:-$HOME/.config}/local.vigelaris.dev/cameras.json`.
- Windows — `%APPDATA%\local.vigelaris.dev\cameras.json`.

```json
[{"name":"2 этаж холл","stream":"c300-hall-test"}]
```

Пример предполагает, что источник уже настроен в локальном шлюзе go2rtc на `127.0.0.1:1984`. Учётные данные остаются в шлюзе. Для C300 на MX Linux действуют ранее проверенные условия доступа к камере. Режим JPEG на Linux использует системные Python GI и GStreamer. [Диагностика доступа C300](media-spike.md#живой-просмотр-c300-в-vigelaris)

В сборку входят интерфейс и локальный API. Шлюз, кодеки и пользовательские данные подключаются на целевой машине.
