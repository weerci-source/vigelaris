# Обработка ошибок в ExprodesR

Документ описывает единый сквозной контракт обработки ошибок: от `CoreError` в Rust до локализованного сообщения в UI.

Правила обязательны для всего кода проекта:

* Rust;
* TypeScript;
* Svelte;
* API/transport layer;
* локализации.

Главный принцип:

> **Ошибка должна оставаться структурой до самого последнего этапа отображения пользователю.**

Строка является представлением ошибки, а не самой ошибкой.

---

# 0. TL;DR

1. **Никогда не передавайте ошибку как голую строку**, если она может быть представлена структурой `CoreError` / `ApiError`.
2. У каждой пользовательской ошибки должен быть **стабильный `key`**.
3. `key` — идентификатор локализации, а не текст сообщения.
4. `code` — машинная категория ошибки, `key` — конкретная причина.
5. `args` передаются отдельными значениями и не должны предварительно склеиваться через `format!`.
6. `severity` используется для определения серьёзности ошибки и поведения UI.
7. Текст ошибки формируется **только на клиенте** через `key` + `args`. Сервер не передает текстовых сообщений.
8. Клиент локализует ошибки через `translateError()` / `i18n.t(key, args)`.
9. Внутренние ошибки и stack trace **не должны попадать в пользовательское сообщение**.
10. Полная техническая ошибка должна сохраняться в логах через `technical_message`.
11. Ошибки базы данных, файловой системы и других внутренних подсистем должны сохранять исходную ошибку для диагностики, но пользователь должен получать безопасное сообщение.
12. Сетевые ошибки клиента и HTTP-ошибки сервера — разные классы ошибок.
13. Неожиданная ошибка должна попадать в единый `internal_error` / `client_internal_error`. `InternalError` создаётся **только** через `CoreError::internal()` / `internal_warning()`.
14. Для диагностики production-ошибок должен использоваться `request_id` / `correlation_id`.
15. Все ключи локализации хранятся в `keys.rs`. Каждый новый `key` должен быть добавлен во все поддерживаемые словари.

---

# 1. Архитектура

Полный путь ошибки:

```text
core-models::CoreError
    {
        key,
        code,
        severity,
        args,
        file,
        line,
        function,
        technical_message,  // только для логов, #[serde(skip)]
        request_id
    }
        │
        ▼
core-api::response::ApiError
    {
        key,
        code,
        severity,
        args,
        request_id
    }
        │
        ▼
DispatchResponse::err
        │
        ▼
JSON
{
    "ok": false,
    "error": {
        "key": "...",
        "code": "...",
        "severity": "...",
        "args": [...],
        "request_id": "..."
    }
}
        │
        ▼
client/core/transport.ts
        │
        ▼
ApiCallError extends Error
    {
        api: ApiError
    }
        │
        ├── translateError(e.api)
        │
        └── i18n.t(e.api.key, e.api.args)
        │
        ▼
локализованная строка в UI
```

Каждый слой обязан сохранять структурированную информацию.

Запрещено:

```text
CoreError → String → ApiError
ApiError → String → Svelte
```

Правильно:

```text
CoreError → ApiError → ApiCallError → translated string
```

Последнее преобразование в строку происходит только непосредственно перед отображением.

---

# 2. Контракт ошибки

## 2.1. Поля ошибки

Основной контракт:

```text
CoreError / ApiError
├── key
├── code
├── severity
├── args
└── diagnostic metadata       (только CoreError: file/line/technical_message)
```

### `key`

`key` — стабильный идентификатор конкретной ошибки.

Он используется для локализации.

Пример:

```text
api_generate_report_invalid_template_id
```

`key` не должен содержать пользовательский текст.

Неправильно:

```text
"Invalid template id: 123"
```

Правильно:

```text
"api_generate_report_invalid_template_id"
```

---

## 2.2. `code`

`code` — машинная категория ошибки.

Он отвечает на вопрос:

> К какому классу действия относится ошибка?

Допустимые значения (`ErrorCode`):

```text
DatabaseError       — операции с БД
CalculationError    — расчёты (core-calc)
ValidationError     — пользовательская валидация
ParseError          — разбор
InternalError       — мы не знаем причину
AuthError           — аутентификация / авторизация
IOError             — файловые операции вне БД
Unknown             — fallback
```

`code` не заменяет `key`.

Пример:

```text
code = ValidationError
key  = api_generate_report_invalid_template_id
```

Это означает:

* `ValidationError` — общая категория;
* `api_generate_report_invalid_template_id` — конкретная причина.

### Правило

Если UI или другой программный код должен принять решение о типе ошибки, использовать `code`.

Если необходимо получить текст ошибки, использовать `key` + `args`.

---

# 3. `severity`

Допустимые значения:

```text
info
warning
error
critical
```

`severity` описывает серьёзность ошибки, а не её тип.

Например:

```text
code = ValidationError
severity = warning
```

или:

```text
code = DatabaseError
severity = error
```

UI может использовать `severity` для:

* CSS;
* цвета;
* иконки;
* типа notification;
* поведения toast/dialog;
* необходимости блокировки дальнейшего действия.

`severity` не используется как текст сообщения.

Пример:

```svelte
<div
    class="err"
    class:warn={error.severity === "warning"}
>
    {translateError(error)}
</div>
```

---

# 4. `args`

`args` содержит значения, необходимые для локализации.

Количество аргументов должно соответствовать количеству плейсхолдеров.

Например:

```json
{
    "validation_not_equal_dimension": "Template '{0}' expects {1} genomes, got {2}"
}
```

должно иметь:

```text
args:
    [
        template_name,
        expected,
        actual
    ]
```

## Неправильно

```rust
CoreError::validation(keys::validation::NOT_EQUAL_DIMENSION)
    .with_args(vec![format!("{}|{}|{}", name, expected, actual)])
```

Здесь локализатор получает один аргумент вместо трёх.

## Правильно

```rust
CoreError::validation(keys::validation::NOT_EQUAL_DIMENSION)
    .with_args(vec![name.into(), expected.to_string(), actual.to_string()])
```

### Правило

> **Количество `{N}` в шаблоне должно соответствовать количеству элементов `args`.**

Аргументы не должны предварительно склеиваться в одну строку. Это позволяет локализации менять порядок элементов.

Например:

```text
English:
Template '{0}' expects {1} genomes, got {2}

Другой язык:
Получено {2} геномов, хотя шаблон «{0}» ожидает {1}
```

---

# 5. Безопасность пользовательских данных

В `args` (которые уходят в UI) **запрещено** помещать:

* stack trace;
* SQL;
* connection string;
* пароли;
* токены;
* API keys;
* внутренние пути файловой системы;
* внутренние hostname;
* секретные параметры конфигурации;
* содержимое файлов, не предназначенное для пользователя;
* необработанные диагностические данные сторонних библиотек.

Особенно важно для ошибок БД и IO. Все технические детали должны уходить в `technical_message`.

## Неправильно

```rust
return Err(CoreError::db_err(keys::db::FAILED_TO_QUERY)
    .with_args(vec![e.to_string()])) // <-- Утечка SQL ошибки!
```

## Правильно

```rust
return Err(CoreError::db_err(keys::db::FAILED_TO_QUERY)
    .with_args(vec!["create_population".to_string()]) // <-- Только безопасные данные
    .with_tech(format!("sqlx: {}", e)));              // <-- Техника в лог
```

---

# 6. User-facing и internal errors

Все ошибки должны концептуально разделяться на два уровня.

## 6.1. User-facing error

Ошибка, которую пользователь может понять и по которой может что-то сделать.

Примеры:

```text
validation_locus_name_required
api_generate_report_invalid_template_id
db_population_not_found
auth_permission_denied
```

Такие ошибки могут иметь конкретный локализованный текст.

---

## 6.2. Internal / technical error

Ошибка, предназначенная прежде всего для диагностики.

Примеры:

```text
sqlx::Error
serde_json::Error
filesystem error
unexpected invariant violation
panic
```

Пользователь не должен получать техническую структуру такой ошибки целиком.

Вместо этого:

```text
code = InternalError
key  = internal_error
args = []
severity = critical        (или warning для internal_warning)
request_id = <id>
```

а полная причина записывается в `technical_message`.

### Создание `InternalError`

`InternalError` создаётся **исключительно** через:

* `CoreError::internal(msg)` — severity `critical`;
* `CoreError::internal_warning(msg)` — severity `warning`.

Оба варианта:

* фиксируют `key = "internal_error"`, `args = []`;
* записывают `msg` в `technical_message`;
* автоматически заполняют `file` / `line`.

---

# 7. Request ID / Correlation ID

Для production-диагностики используется идентификатор запроса:

```text
request_id
```

или эквивалентный:

```text
correlation_id
```

Он позволяет связать:

```text
UI error
    ↓
API request
    ↓
server log
    ↓
original exception
    ↓
stack trace
```

Пример пользовательского сообщения:

```text
Произошла внутренняя ошибка.
Код: 8c7f31
```

В логе:

```text
request_id=8c7f31
error=db connection refused
stack_trace=...
```

### Правило

`request_id` — **отдельное поле** `ApiError`. Он не входит в `args` и не подставляется в шаблон `internal_error` автоматически. UI отображает его отдельно (например, как строку под сообщением), если поле присутствует.

`request_id` не должен использоваться вместо `key` или `code`.

---

# 8. Rust: конструкторы `CoreError`

В проекте используется паттерн **Builder**. Прямое использование `CoreError::from_key` в бизнес-коде запрещено.

## 8.1. Пользовательские ошибки

Принимают `key` из `keys.rs`. Автоматически заполняют `file`/`line`.

```rust
// Без аргументов
CoreError::validation(keys::validation::CAA_P_REQUIRES_3_GENOMES)

// С аргументами
CoreError::calc_err(keys::calc::INSUFFICIENT_OPERANDS)
    .with_args(vec![op.to_string()])

CoreError::db_err(keys::db::POPULATION_NOT_FOUND)
    .with_args(vec![id.to_string()])

CoreError::io_err(keys::io::EXPORT_FAILED)
```

## 8.2. Технические ошибки

Принимают только технический текст (уходит в лог). 

```rust
CoreError::internal("unexpected serde error")
CoreError::internal_warning("telemetry failed to flush")
CoreError::db_tech("sqlx connection refused")
CoreError::parse_tech("unexpected token at pos 42")
```

## 8.3. Билдеры

* `.with_args(Vec<String>)` — для подстановки в UI (`{0}`, `{1}`).
* `.with_tech(impl Into<String>)` — для сохранения технической причины в лог.

---

# 9. Каталог ключей `keys.rs`

Все ключи локализации хранятся в `crates/core-models/src/keys.rs` в виде констант.

```rust
pub mod validation {
    pub const CAA_P_REQUIRES_3_GENOMES: &str = "validation_caa_p_requires_3_genomes";
}
```

Это даёт:
1. Защиту от опечаток на этапе компиляции.
2. Автодополнение в IDE.
3. Единый список всех возможных ошибок.

В коде запрещено писать `"validation_..."` строкой. Только `keys::...`.

---

# 10. Правило выбора конструктора

| Ситуация                                                              | Использовать                                                     |
| --------------------------------------------------------------------- | ---------------------------------------------------------------- |
| Нарушение внутреннего инварианта, panic, неизвестная причина          | `CoreError::internal(msg)`                                       |
| Восстанавливаемая деградация (телеметрия, кэш)                        | `CoreError::internal_warning(msg)`                               |
| Разовая user-facing валидация                                         | `CoreError::validation(key)` + `.with_args()`                    |
| Ошибка расчёта                                                        | `CoreError::calc_err(key)` + `.with_args()`                      |
| Ошибка разбора (user-facing)                                          | `CoreError::parse_err(key)` + `.with_args()`                     |
| Ошибка БД (без специфичного ключа)                                    | `CoreError::db_tech(msg)`                                        |
| Ошибка БД (со специфичным ключом)                                     | `CoreError::db_err(key)` + `.with_tech()`                        |
| Ошибка файловых операций                                              | `CoreError::io_err(key)` + `.with_tech()`                        |
| Not found в слое X                                                    | `<Соответствующий конструктор слоя>(keys::X::..._NOT_FOUND)`     |

---

# 11. Не теряйте исходную ошибку

При оборачивании технической ошибки необходимо сохранять исходный контекст для логов.

## Неправильно

```rust
.map_err(|_| CoreError::internal("database failed"))?;
```

Теряются: исходная ошибка, операция, диагностический контекст.

---

## Правильно

```rust
.map_err(|e| {
    CoreError::db_tech(format!("operation=create_population, error={e}"))
})?;
```

---

# 12. Где брать `key`

Формат:

```text
<area>_<subsystem>_<reason>
```

Примеры:

```text
api_generate_report_invalid_template_id
validation_locus_name_required
db_query_failed
parser_invalid_genotype
calc_invalid_dimension
io_export_failed
```

---

# 13. Namespace ключей

| Prefix         | Слой                                                          |
| -------------- | ------------------------------------------------------------- |
| `api_*`        | `core-api`                                                    |
| `db_*`         | `core-db`                                                     |
| `calc_*`       | `core-calc`                                                   |
| `parser_*`     | parser / `rpn.rs`                                             |
| `validation_*` | `core-models` validation                                      |
| `io_*`         | файловые операции вне БД                                      |
| `auth_*`       | аутентификация / авторизация                                  |
| `client_*`     | frontend / transport                                          |

---

# 14. Уникальность ключей

Каждая конкретная пользовательская причина должна иметь собственный `key`.

Неправильно: `validation_error` для десяти разных причин.
Правильно: `validation_locus_name_required`, `validation_locus_name_invalid`.

---

# 15. Добавление нового ключа

Алгоритм:
1. Добавить константу в `crates/core-models/src/keys.rs`.
2. Использовать её в коде.
3. Обновить `client/src/locales/ru.json` и `en.json`.

Отсутствующий перевод — деградация (покажется `key`), но не поломка.

---

# 16. TypeScript / Svelte

## 16.1. Не превращайте ошибку в строку раньше времени

Неправильно:

```ts
} catch (e) {
    error = e instanceof Error ? e.message : String(e);
}
```

Проблема: теряются `key`, `args`, `severity`, `code`.

---

## 16.2. Правильный вариант

Используйте:

```ts
} catch (e) {
    error = toApiError(e);
}
```

где тип: `ApiError | null`.

---

# 17. `errorMessage()`

Для компонентов, которые не могут хранить `ApiError`:

```ts
function errorMessage(e: unknown): string {
    if (e instanceof ApiCallError) {
        return translateError(e.api);
    }
    if (e instanceof Error) {
        return e.message;
    }
    return String(e);
}
```

---

# 18. `translateError()`

Центральная функция:

```ts
export function translateError(err: ApiError): string {
    const translated = i18n.t(err.key, err.args);
    if (translated !== err.key) return translated;
    return i18n.t("unknown_error");
}
```

Логика:
1. Если `key` найден в словаре → возвращается перевод.
2. Если не найден → возвращается `unknown_error`.

---

# 19. Использование `useQuery` / `useMutation`

Поле `error` должно иметь тип `ApiError | null`.

```svelte
{#if query.error}
    <div class="err" data-severity={query.error.severity}>
        {translateError(query.error)}
    </div>
{/if}
```

---

# 20. Ошибки в списках (например, `Calc.svelte`)

Нельзя показывать `key` напрямую.

Неправильно: `{r.error?.key ?? t("unknown_error")}`
Правильно: `{r.error ? translateError(r.error) : t("unknown_error")}`

---

# 21. `severity` — не текст

`severity` используется только для стилей и логики, не как сообщение.

---

# 22. Transport errors

Клиентские ошибки (сеть, timeout, aborted) используют namespace `client_*`.
HTTP ошибки (4xx/5xx) должны сохранять структуру серверного `ApiError`.

Нельзя заменять HTTP 500 + `ApiError` на `client_network_error`.

---

# 23. Неожиданные ошибки

* **Server-side:** `CoreError::internal(msg)`.
* **Frontend:** `toApiError(e)` → `client_internal_error`.

---

# 24. Логирование и БД

* UI получает `key, code, severity, args, request_id`.
* Лог содержит `technical_message`, оригинальный exception, stack trace.
* Для БД: `sqlx::Error` никогда не попадает в `args`.

---

# 25. Ошибки parser, validation

* `parser_*` — ошибки разбора.
* `validation_*` — ошибки валидации.
* `api_*` — ошибки на границе API.

---

# 26. Ошибка «не найдено»

Класс действия определяется слоем:

| Что не найдено    | `code`             | Пример `key`                    |
| ----------------- | ------------------ | ------------------------------- |
| аллель в расчёте  | `CalculationError` | `calc_allele_not_found`         |
| популяция         | `DatabaseError`    | `db_population_not_found`       |
| файл БД           | `DatabaseError`    | `db_file_not_found`             |
| файл отчёта       | `IOError`          | `io_report_not_found`           |
| шаблон            | `ValidationError`  | `validation_template_not_found` |

---

# 27. Правило для `file`, `line`, `function`

Заполняются автоматически (`#[track_caller]`).
Ручное указание нужно только при вызове `CoreError::from_key`.

---

# 28. Язык и локализация

Сервер не знает язык клиента. Перевод делает только клиент.

---

# 29. Fallback chain

```text
ApiError.key
      │
      ▼
i18n.t(key, args)
      │
      ├── translation exists   →  translated text
      │
      └── translation missing  →  i18n.t("unknown_error")
```

---

# 30. Антипаттерны

| Антипаттерн | Почему плохо |
| ----------- | ------------ |
| `CoreError::validation(format!(...))` | Текст уходит в UI, ломает локализацию |
| `CoreError::from_key` в бизнес-коде | Низкий уровень, обход проверок |
| SQL / путь файла в `args` | Утечка внутренней информации |
| `throw new Error()` для API error | Отсутствует `code` / `key` |
| HTTP 500 → `network_error` | HTTP response был получен |
| Новый key без добавления в `keys.rs` | Нет компиляционной проверки |
| `e.message` как первое значение | Ломает клиентскую локализацию |

---

# 31. Чек-лист Rust перед PR

* [ ] Нет `from_key` в бизнес-коде.
* [ ] `InternalError` создаётся только через `CoreError::internal()` / `internal_warning()`.
* [ ] Все новые `key` добавлены в `keys.rs`.
* [ ] Количество `args` соответствует `{N}`.
* [ ] Аргументы не склеиваются через `format!`.
* [ ] Технический текст — в `technical_message` (`.with_tech()`), не в `args`.
* [ ] Для `IOError` / `DatabaseError` `args` не содержат путей/системных сообщений.
* [ ] Новые ключи добавлены в `ru.json` и `en.json`.

---

# 32. Чек-лист TypeScript / Svelte перед PR

* [ ] Нет `e instanceof Error ? e.message : String(e)`.
* [ ] Используется `toApiError(e)`.
* [ ] Ошибка хранится как `ApiError | null`.
* [ ] UI использует `translateError(error)`.
* [ ] `error.key` не показывается напрямую.
* [ ] `severity` используется только для визуального представления.
* [ ] `fallbackFor` не содержит удалённых кодов.

---

# 33. Чек-лист API / transport

* [ ] Структурированный `ApiError` не преобразуется в обычный `Error`.
* [ ] HTTP status и API error различаются.
* [ ] Network failure не маскируется под server error.
* [ ] Некорректный response → `client_malformed_response`.
* [ ] Неожиданная ошибка → `client_internal_error`.

---

# 34. Минимальный пример полного цикла

Rust:

```rust
return Err(CoreError::validation(
    keys::api::GENERATE_REPORT_INVALID_TEMPLATE_ID
).with_args(vec![req.template_id]));
```

API:

```json
{
    "ok": false,
    "error": {
        "key": "api_generate_report_invalid_template_id",
        "code": "ValidationError",
        "severity": "error",
        "args": ["123"],
        "request_id": "req-8c7f31"
    }
}
```

Svelte:

```svelte
{#if error}
    <div class="err" data-severity={error.severity}>
        {translateError(error)}
    </div>
{/if}
```

Результат:

```text
Недопустимый идентификатор шаблона: 123
```

---

# 35. Минимальный пример технической ошибки

Rust:

```rust
.map_err(|e| CoreError::db_tech(format!("operation=create_population, error={e}")))?
```

UI:

```text
Не удалось выполнить операцию.
```

Лог:

```text
[custom] database_error at db.rs:42 — operation=create_population, error=<sqlx error>
```

---

# 36. Архитектурное правило

Три разных представления одной ошибки:

```text
1. Domain / technical error  (CoreError с technical_message)
        ↓
2. API error                 (ApiError без message)
        ↓
3. Localized UI text         (string)
```

Только UI имеет право окончательно потерять структуру ошибки.

---

# 37. Главный принцип проекта

Всегда сохраняйте как можно больше структуры до последнего возможного момента.

Правильно:

```text
original error → CoreError → ApiError → ApiCallError → translateError() → string
```

Неправильно:

```text
original error → String → Error → String
```

---

# 38. Структура файлов проекта

```text
crates/core-models/src/error.rs
    ErrorCode, ErrorSeverity
    CoreError (from_key, конструкторы, билдеры)

crates/core-models/src/keys.rs
    Все константы ключей локализации (namespace: validation, calc, db...)

crates/core-api/src/response.rs
    ApiError
    DispatchResponse

crates/core-api/tests/errors_test.rs
    Интеграционные тесты ApiError::from

client/src/core/types.ts
    TypeScript ApiError

client/src/core/transport.ts
    ApiCallError, dispatch, transport errors

client/src/core/errors.ts
    translateError, toApiError, useQuery, useMutation

client/src/locales/ru.json, en.json
    translations
```

---

# 39. Краткое правило для разработчика

Если нужно добавить новую ошибку:

```text
1. Определите code (§2.2).
2. Придумайте конкретный key (§12, §13).
3. Добавьте константу в keys.rs (§9).
4. Используйте CoreError::<layer>_err(key) (§10).
5. Если нужны параметры — добавьте .with_args(vec![...]) (§4).
6. Если есть техническая причина — добавьте .with_tech(msg) (§11).
7. Не помещайте технические детали в args (§5).
8. Добавьте key в ru.json и en.json (§15).
9. На клиенте используйте translateError() (§18).
10. Проверьте fallback для отсутствующего перевода (§29).
11. Если ошибка unexpected — используйте CoreError::internal() (§6.2).
12. Сохраните request_id, если он доступен (§7).
```

---

# 40. Итоговый контракт

Контракт `ApiError`:

```text
{
    key,
    code,
    severity,
    args,
    request_id         (когда реализовано)
}
```

При этом:

```text
key
    = что именно произошло для целей локализации

code
    = к какому классу действия относится ошибка

severity
    = насколько ошибка серьёзна

args
    = параметры локализованного сообщения

request_id
    = как найти техническую ошибку в логах
```

Для `InternalError` контракт **жёсткий**:

```text
code      = "InternalError"
key       = "internal_error"     (всегда)
args      = []                   (всегда)
severity  = "critical"           (или "warning" для internal_warning)
request_id = <id>, если доступен
```

Причина — в `technical_message` (Rust) и в логах, по `request_id`.

А исходная техническая ошибка:

```text
original error
stack trace
internal context
```

остаётся на серверной/диагностической стороне и не становится пользовательским текстом.

> **Структура ошибки — до UI. Локализация — на клиенте. Технические детали — в логах. Пользователь получает только безопасное локализованное сообщение.**