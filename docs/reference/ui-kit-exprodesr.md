# UI Kit и правила проектирования интерфейса ExprodesR

## 1. Назначение документа

Этот документ определяет единые правила проектирования интерфейса ExprodesR на Svelte.

Документ описывает:

* дизайн-токены;
* цвета и типографику;
* spacing и размеры;
* базовые UI-компоненты;
* составные компоненты;
* layout и контейнеры;
* правила создания `.svelte`-компонентов;
* границы ответственности компонентов;
* управление UI-состоянием;
* формы и валидацию;
* loading / empty / error / disabled-состояния;
* accessibility;
* responsive-поведение;
* правила работы с overflow;
* правила использования inline styles;
* правила создания новых компонентов;
* требования к PR.

Документ не должен превращаться в каталог всех компонентов проекта. Он задаёт **правила проектирования**, которым должны следовать конкретные компоненты.

---

# 2. Главный принцип

Интерфейс строится по принципу:

> **Сначала семантика и поведение, затем визуальное оформление.**

Компонент должен иметь:

1. понятную ответственность;
2. предсказуемое состояние;
3. корректную HTML-семантику;
4. единый визуальный стиль;
5. минимальное количество собственных правил;
6. возможность повторного использования, если его поведение действительно универсально.

Не следует создавать компонент только ради того, чтобы вынести несколько строк HTML.

Не следует создавать универсальный компонент только потому, что два блока выглядят одинаково.

Главный критерий повторного использования:

> Повторяется не только разметка, но и смысл, поведение или правила взаимодействия.

---

# 3. Архитектура интерфейса

UI ExprodesR разделяется на три уровня.

```text
Page
 └── Feature
      └── UI
```

## 3.1. Page

Page отвечает за:

* структуру страницы;
* загрузку данных;
* orchestration нескольких feature-компонентов;
* routing/navigation;
* передачу данных в feature-компоненты;
* координацию page-level состояний.

Page не должна содержать реализацию универсального UI.

Плохо:

```svelte
<!-- Page.svelte -->
<div class="custom-card">
    ...
</div>

<div class="custom-card">
    ...
</div>
```

если этот `card` является повторяющейся частью интерфейса.

---

## 3.2. Feature

Feature-компонент отвечает за конкретную область приложения или предметную задачу.

Примеры:

```text
components/
├── compare/
│   ├── AlleleCell.svelte
│   ├── CompareTable.svelte
│   └── CompareToolbar.svelte
│
├── settings/
│   ├── SettingsGeneral.svelte
│   └── SettingsAdvanced.svelte
```

Feature-компонент может знать о:

* доменной модели;
* API;
* бизнес-правилах;
* специфических состояниях конкретного раздела;
* предметной терминологии.

Но feature-компонент не должен создавать собственную альтернативу существующему UI-kit.

---

## 3.3. UI

UI-компоненты являются максимально универсальными.

Примеры:

```text
components/ui/
├── Button.svelte
├── Select.svelte
├── Modal.svelte
├── ErrorMessage.svelte
├── Input.svelte
└── Tabs.svelte
```

UI-компонент не должен знать о конкретном домене.

Например:

```svelte
<Button />
```

может знать о:

* `disabled`;
* `loading`;
* `variant`;
* `size`;

но не должен знать о:

```text
genotype
allele
chromosome
sample
variant
```

---

# 4. Правило выбора между HTML и компонентом

Не каждый повторяющийся элемент требует `.svelte`-компонента.

## 4.1. Использовать обычный HTML + canonical class

Если элемент:

* не содержит собственного поведения;
* не требует состояния;
* не имеет сложной accessibility-логики;
* является простым визуальным элементом,

используется обычный HTML.

Например:

```svelte
<div class="card">
    ...
</div>
```

или:

```svelte
<button class="btn primary">
    Save
</button>
```

если для этого проекта такой вариант является допустимым canonical pattern.

---

## 4.2. Использовать `.svelte`-компонент

Компонент следует создавать, если он содержит:

* поведение;
* состояние;
* keyboard interaction;
* сложную accessibility-логику;
* повторяющуюся структуру;
* повторяющуюся бизнес-нейтральную механику.

Например:

```text
Modal.svelte
Select.svelte
Tabs.svelte
```

оправданы не только визуально, но и поведением.

---

# 5. Структура проекта

Рекомендуемая структура:

```text
src/
├── app.css
│
├── components/
│   ├── ui/
│   │   ├── Button.svelte
│   │   ├── Input.svelte
│   │   ├── Select.svelte
│   │   ├── Modal.svelte
│   │   └── ErrorMessage.svelte
│   ├── NotificationCenter.svelte
│   │
│   ├── compare/
│   │   ├── AlleleCell.svelte
│   │   ├── CompareTable.svelte
│   │   └── CompareToolbar.svelte
│   │
│   └── settings/
│       └── ...
│
├── routes/
│   └── ...
│
└── lib/
    └── ...
```

Правило:

> Чем более универсален компонент, тем выше он находится в архитектуре.

---

# 6. Design Tokens

Все основные визуальные значения должны быть централизованы.

Основное место:

```text
app.css
```

Токены должны использоваться для:

* цветов;
* фона;
* текста;
* border;
* radius;
* spacing;
* размеров элементов;
* typography;
* shadow;
* z-index, если используется системно.

Пример:

```css
:root {
    --color-bg: ...;
    --color-surface: ...;
    --color-text: ...;
    --color-muted: ...;
    --color-border: ...;
    --color-primary: ...;
    --color-danger: ...;

    --space-1: ...;
    --space-2: ...;
    --space-3: ...;
    --space-4: ...;

    --radius-sm: ...;
    --radius-md: ...;
}
```

Компоненты не должны самостоятельно придумывать новые значения для уже существующей категории.

Плохо:

```css
padding: 13px;
color: #4d83ff;
border-radius: 7px;
```

если соответствующие значения уже существуют в tokens.

---

# 7. Single Source of Change

Для каждого визуального свойства должна существовать понятная точка изменения.

Например:

```text
цвет primary
    ↓
design token
    ↓
canonical class / component
    ↓
страницы
```

Не следует:

```text
Page A → свой blue
Page B → другой blue
Page C → ещё один blue
```

если все они обозначают одну и ту же семантику.

---

# 8. Цвета

Цвет должен описывать **смысл**, а не конкретный оттенок.

Предпочтительно:

```css
--color-primary
--color-success
--color-warning
--color-danger
--color-info
--color-muted
```

а не:

```css
--blue-1
--blue-2
--green-3
```

если цвета используются именно как семантические роли.

## 8.1. User-facing состояния

Для состояний:

```text
success
warning
error
info
```

используются единые визуальные правила.

Например:

```text
.alert.success
.alert.warning
.alert.err
.alert.info
```

---

# 9. Typography

Типографика является частью UI-kit и не должна задаваться произвольно в каждом компоненте.

Необходимо централизовать:

* font-family;
* базовый font-size;
* line-height;
* основные font-weight;
* размеры заголовков;
* размеры secondary/muted текста.

Пример логической шкалы:

```text
body
small
label
caption
h3
h2
h1
```

Если конкретному компоненту требуется нестандартный размер текста, это должно быть обосновано его ролью.

Не следует создавать:

```css
font-size: 13px;
```

в каждом компоненте отдельно.

---

# 10. Spacing

Spacing должен использовать единую шкалу.

Например:

```text
--space-1
--space-2
--space-3
--space-4
--space-5
--space-6
```

Использовать spacing tokens для:

* `padding`;
* `margin`;
* `gap`;
* расстояния между label и control;
* расстояния между элементами формы;
* расстояния между секциями.

Принцип:

> Повторяется визуальное расстояние — используется один и тот же spacing token.

---

# 11. Canonical CSS Classes

Для часто используемых визуальных элементов должны существовать canonical classes.

Например:

```text
.btn
.input
.select
.tabs
.tab
.card
.pane
.alert
.badge
```

Если для одного визуального смысла уже существует canonical class, не следует создавать альтернативу:

```css
.my-special-button
.custom-button
.action-button
```

без необходимости.

---

# 12. Atoms

Atoms — простейшие UI-элементы.

Примеры:

```text
Button
Input
Select
Checkbox
Icon
Tab
Badge
```

Atom должен иметь минимальную ответственность.

Например:

```text
Button
```

может отвечать за:

* визуальный вариант;
* размер;
* disabled;
* loading;
* keyboard interaction.

Но не должен отвечать за загрузку данных страницы.

---

# 13. Molecules

Molecule объединяет несколько атомов в осмысленный UI-блок.

Примеры:

```text
Field
Alert
FormRow
Badge
Card
Toolbar
```

Например:

```text
Field
 ├── Label
 ├── Input
 ├── Hint
 └── Error
```

---

# 14. Containers

Container определяет layout и размещение.

Примеры:

```text
card
pane
table-scroll
layout
```

Container не должен без необходимости знать бизнес-логику.

---

# 15. Card и Pane

Не следует создавать множество вариантов:

```text
box
wrapper
container
panel
card2
section-box
```

если они решают одну и ту же задачу.

Используются согласованные конструкции:

```html
<div class="card">
    ...
</div>
```

и:

```html
<div class="pane">
    ...
</div>
```

## Card

`card` используется для визуального группирования содержимого.

## Pane

`pane` используется для layout-контейнеров, особенно когда внутри нужен:

* flex/grid;
* ограниченный размер;
* overflow;
* scrolling.

---

# 16. Overflow

Overflow должен быть преднамеренным.

Для flex/grid layouts особенно важно:

```css
min-height: 0;
```

если дочерний элемент должен корректно занимать оставшееся пространство и прокручиваться.

Типичный паттерн:

```css
.pane {
    display: flex;
    flex-direction: column;
    min-height: 0;
}

.table-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
}
```

Не следует добавлять:

```css
overflow: hidden;
```

только для устранения визуального симптома.

Сначала необходимо определить, где именно должен находиться scroll container.

---

# 17. Layout

Layout должен быть предсказуемым.

Если интерфейс использует desktop-oriented layout:

```css
grid-template-columns: 220px 1fr;
```

это должно быть осознанным решением.

Если приложение предполагает работу на меньших ширинах, необходимо определить:

* минимальную ширину;
* breakpoint;
* поведение sidebar;
* перенос toolbar;
* поведение таблиц;
* минимальные размеры интерактивных элементов.

Нельзя считать responsive-поведение «автоматическим».

---

# 18. Viewport Height

Если приложение является desktop/Tauri-приложением и рассчитано на фиксированное окно, использование:

```css
height: 100vh;
```

допустимо при явном понимании этого ограничения.

Если приложение должно корректно работать в браузере на мобильных устройствах, viewport units должны быть выбраны с учётом современного поведения viewport.

Главное правило:

> Ограничение должно быть осознанным, а не случайным побочным эффектом layout.

---

# 19. Semantic HTML

Всегда использовать нативный HTML, если он решает задачу.

Использовать:

```html
<button>
```

для действия.

Использовать:

```html
<a>
```

для навигации.

Использовать:

```html
<label>
```

для label формы.

Использовать:

```html
<nav>
<main>
<section>
<header>
<footer>
```

там, где это соответствует смыслу.

Не следует делать:

```html
<div onclick="...">
```

вместо `button`.

---

# 20. Component Props

Props должны описывать внешний контракт компонента.

Хорошо:

```text
variant
size
disabled
loading
value
label
error
```

Плохо:

```text
doEverything
mode2
special
isMagic
```

Названия props должны быть семантическими.

Компонент не должен принимать десятки props, если это скрывает неправильную архитектуру.

Если компонент начинает выглядеть как:

```text
Component
 ├── 20+ props
 ├── множество условий
 └── несколько независимых режимов
```

следует проверить, не являются ли это несколькими разными компонентами.

---

# 21. State Ownership

У каждого состояния должен быть один владелец.

Принцип:

> State принадлежит ближайшему компоненту, который действительно управляет этим состоянием.

Например:

```text
Page
 └── Modal
```

Если открытие modal определяется страницей:

```text
Page owns isOpen
Modal receives isOpen
```

Не следует одновременно хранить:

```text
Page.isOpen
Modal.internalIsOpen
```

без необходимости.

Иначе возникает рассинхронизация.

---

# 22. Derived State

Если значение можно вычислить из существующего состояния, его не следует хранить отдельно.

Плохо:

```text
items
filteredItems
itemsCount
```

если `filteredItems` и `itemsCount` полностью вычисляются из `items`.

Предпочтительно:

```text
items
filter
→ derived filteredItems
→ derived count
```

Правило:

> Не хранить то, что можно надёжно вычислить.

---

# 23. Server State и UI State

Необходимо различать:

### Server state

Данные API:

```text
samples
genotypes
variants
settings
```

### UI state

Состояния интерфейса:

```text
isModalOpen
selectedTab
isDropdownOpen
isLoading
searchText
```

Не следует смешивать их без необходимости.

Например:

```text
API loading
```

не должен автоматически означать:

```text
весь экран disabled
```

если операция затрагивает только один контрол.

---

# 24. Loading State

Каждая асинхронная операция должна иметь понятное состояние.

Возможные состояния:

```text
idle
loading
success
error
```

или более специализированная модель, если она нужна.

Нельзя оставлять пользователя без обратной связи во время длительной операции.

Для кнопки предпочтительно:

```text
Save
↓
Saving...
```

и блокировка повторного запуска, если повторный запуск опасен.

---

# 25. Empty State

Пустой результат должен отличаться от ошибки.

Например:

```text
Loading
```

не равно:

```text
No results
```

и не равно:

```text
Failed to load
```

Минимальная модель:

```text
loading
empty
content
error
```

Для таблиц и списков необходимо явно определить empty state.

---

# 26. Error State

Ошибки API должны проходить через систему обработки ошибок проекта.

Поток:

```text
API
 ↓
ApiError
 ↓
translateError
 ↓
Alert / Field error / inline error
```

UI не должен самостоятельно разбирать:

```text
error.message
```

или показывать техническую ошибку напрямую.

Например, не следует:

```svelte
<div>{error.message}</div>
```

если `error` содержит технические данные.

Используется единая система, определённая в:

```text
error-handling.md
```

---

# 27. Success State

Успешное действие также должно иметь понятную обратную связь, если пользователь должен понимать результат.

Например:

```text
Saving...
Saved
```

или:

```text
Saved successfully
```

Не следует показывать постоянные success-сообщения там, где результат очевиден.

---

# 28. Disabled State

`disabled` используется для предотвращения недопустимого действия.

Не следует использовать disabled только для визуального скрытия проблемы.

Например, если кнопка disabled потому что форма некорректна, пользователь должен понимать причину.

Предпочтительно:

```text
disabled button
+
validation message
```

а не:

```text
disabled button
```

без объяснения.

---

# 29. Forms

Для форм используется единый паттерн:

```text
Field
 ├── Label
 ├── Control
 ├── Hint
 └── Error
```

Например:

```svelte
<label for="sample-name">
    Sample name
</label>

<input
    id="sample-name"
    ...
/>

<div class="hint">
    ...
</div>

<div class="field-error">
    ...
</div>
```

---

# 30. Accessibility формы

Каждый control должен иметь доступное имя.

Для input:

```html
<label for="sample-name">
    Sample name
</label>

<input id="sample-name">
```

При наличии ошибки:

```html
<input
    aria-invalid="true"
    aria-describedby="sample-name-error"
/>

<div id="sample-name-error">
    ...
</div>
```

Hint также может быть связан через:

```text
aria-describedby
```

---

# 31. Required Fields

Обязательное поле должно быть обозначено явно.

Например:

```text
Sample name *
```

Но визуального `*` недостаточно, если accessibility-контракт этого не отражает.

Необходимо определить единый паттерн для required fields и использовать его во всех формах.

---

# 32. Button

Кнопка должна использовать нативный:

```html
<button>
```

или компонент:

```svelte
<Button />
```

если он предоставляет необходимое поведение.

Основные состояния:

```text
default
hover
focus
active
disabled
loading
```

Если `loading=true`, компонент должен предотвращать повторное действие, если операция не допускает параллельного запуска.

---

# 33. Icon Buttons

Кнопка, содержащая только иконку, должна иметь доступное имя.

Плохо:

```html
<button>
    <Icon name="close" />
</button>
```

Предпочтительно:

```html
<button aria-label="Close">
    <Icon name="close" />
</button>
```

`title` может использоваться как дополнительная подсказка, но не должен быть единственным механизмом accessibility.

---

# 34. Tabs

Необходимо различать:

### Navigation tabs

Если переключение меняет navigation/state страницы, может использоваться соответствующая навигационная модель.

### ARIA tabs

Если это именно tab interface, необходимо реализовать полноценную семантику:

```text
tablist
tab
tabpanel
aria-selected
aria-controls
```

и keyboard interaction.

Нельзя называть компонент «tabs», если фактически это просто набор независимых кнопок.

Для настоящего tab interface необходимо определить:

* focus behavior;
* стрелки Left/Right;
* Home/End;
* active state;
* `aria-selected`;
* связь с `tabpanel`.

---

# 35. Modal

`Modal.svelte` — компонент повышенной accessibility-ответственности.

Modal должен корректно обрабатывать:

* `role="dialog"`;
* `aria-modal="true"`;
* доступное имя;
* focus;
* keyboard;
* Escape;
* закрытие;
* возврат focus после закрытия;
* backdrop;
* body scroll lock, если требуется.

При открытии modal focus должен попадать внутрь dialog.

После закрытия focus должен возвращаться к элементу, который открыл modal.

---

# 36. Select

`Select.svelte` является сложным компонентом и должен иметь единый контракт.

Не следует создавать несколько разных custom-select реализаций без необходимости.

Если используется custom select, должны быть определены:

* keyboard navigation;
* focus;
* opening/closing;
* selection;
* Escape;
* Enter/Space;
* Arrow Up/Down;
* доступное имя;
* screen reader behavior;
* disabled state.

Если нативный:

```html
<select>
```

достаточен, предпочтение следует отдавать ему.

---

# 37. Keyboard Navigation

Все интерактивные элементы должны быть доступны с клавиатуры.

Минимально необходимо обеспечить:

```text
Tab
Shift+Tab
Enter
Space
Escape
Arrow keys
```

там, где соответствующее поведение требуется компоненту.

Нельзя создавать компонент, который работает только мышью.

---

# 38. Focus

Focus state должен быть визуально различим.

Не следует делать:

```css
outline: none;
```

без создания альтернативного focus indicator.

Для интерактивных компонентов focus должен быть:

* видимым;
* стабильным;
* достаточно контрастным.

---

# 39. Responsive Design

Каждый новый layout-компонент должен явно отвечать на вопрос:

> Что происходит, если доступной ширины становится меньше?

Возможные стратегии:

```text
resize
wrap
collapse
scroll
stack
hide secondary content
```

Например:

```text
toolbar
→ wrap
```

или:

```text
wide table
→ horizontal scroll
```

или:

```text
sidebar
→ collapse
```

Нельзя полагаться только на то, что браузер «как-нибудь разместит» элементы.

---

# 40. Таблицы

Таблицы с большим количеством колонок должны иметь отдельный scroll container.

Например:

```html
<div class="table-scroll">
    <table>
        ...
    </table>
</div>
```

Не следует заставлять всю страницу горизонтально прокручиваться только ради одной таблицы.

Если таблица содержит динамические данные, допускается использование динамических inline styles для data-driven отображения.

---

# 41. Inline Styles

Inline style не запрещён абсолютно.

Различаются два случая.

## 41.1. Плохой static inline style

Не следует:

```svelte
<div style="color: red">
```

или:

```svelte
<div style="margin: 13px">
```

если значение является частью design system.

Для этого существуют CSS classes и tokens.

---

## 41.2. Допустимый dynamic style

Допустимо:

```svelte
<div style:background={computedColor}>
```

если цвет вычисляется из данных.

Например:

```text
genotype → visualization color
```

Такой style является частью данных, а не design system.

---

# 42. Rule of Three

Не нужно создавать abstraction после первого совпадения.

Но и копировать один и тот же semantic pattern бесконечно нельзя.

Ориентир:

```text
1 раз → локальная реализация
2 раза → наблюдать
3 раза → рассмотреть abstraction
```

Важно:

> Считается повторение смысла и поведения, а не просто совпадение CSS-свойств.

Например, три разных блока с:

```css
display: flex;
gap: 8px;
```

не означают автоматически необходимость компонента.

---

# 43. Component Extraction

Компонент следует выделять, если:

* он повторяется;
* имеет самостоятельную ответственность;
* имеет собственное поведение;
* его можно назвать;
* его API проще, чем повторение реализации.

Не следует выделять компонент только ради уменьшения количества строк в файле.

Плохо:

```text
TinyWrapper.svelte
TinyLabel.svelte
TinyContainer.svelte
```

если они не дают архитектурной ценности.

---

# 44. Large Components

Большой `.svelte`-файл не является проблемой сам по себе.

Проблема — смешение нескольких ответственностей.

Например:

```text
Settings.svelte
```

не должен одновременно:

* загружать данные;
* валидировать формы;
* реализовывать modal;
* рисовать таблицу;
* содержать сложный select;
* управлять несколькими независимыми feature areas.

Если компонент содержит несколько независимых смысловых частей, их следует разделить.

Разделение должно происходить **по ответственности**, а не просто по количеству строк.

---

# 45. Universal Components

Не следует создавать компоненты с чрезмерной универсальностью.

Плохо:

```text
UniversalPanel
  variant
  mode
  layout
  density
  behavior
  header
  footer
  actions
  ...
```

если фактически это несколько разных компонентов.

Предпочтительно иметь несколько простых компонентов с понятным контрактом.

---

# 46. Local CSS

Local `<style>` допустим для действительно локальной специфики компонента.

Например:

```svelte
<style>
    .allele-cell {
        ...
    }
</style>
```

Но не следует использовать local CSS для создания новой глобальной визуальной системы.

Если правило используется в нескольких местах и является частью общего UI, оно должно быть вынесено в canonical style/token.

---

# 47. app.css

`app.css` является источником:

* design tokens;
* global reset/base;
* typography;
* canonical utility/UI classes;
* общих layout-правил.

Но `app.css` не должен превращаться в бесконтрольный каталог всех CSS-паттернов проекта.

Если глобальный файл становится слишком большим, его можно логически разделить:

```text
styles/
├── tokens.css
├── base.css
├── typography.css
├── components.css
└── layout.css
```

при сохранении единого публичного design-system контракта.

---

# 48. Naming

Svelte-компоненты используют PascalCase:

```text
Button.svelte
Modal.svelte
Select.svelte
AlleleCell.svelte
CompareTable.svelte
```

Имена должны описывать роль компонента.

Плохо:

```text
Box.svelte
Thing.svelte
Common.svelte
Helper.svelte
Generic.svelte
```

если из названия нельзя понять ответственность.

---

# 49. UI и бизнес-логика

UI-компоненты не должны содержать бизнес-логику предметной области.

Плохо:

```svelte
<Button>
    {genotype.status === "..." ? ... : ...}
</Button>
```

если `Button` начинает понимать genotype.

Предпочтительно:

```text
Feature
  ↓
определяет состояние
  ↓
UI Button
```

---

# 50. API и UI

UI не должен напрямую зависеть от низкоуровневого API response, если это приводит к протеканию транспортной модели в UI.

Рекомендуемая схема:

```text
API
 ↓
application/domain state
 ↓
Feature
 ↓
UI component
```

Для ошибок используется:

```text
ApiError
 ↓
translateError
 ↓
UI
```

Система ошибок подробно описана в:

```text
error-handling.md
```

---

# 51. Loading / Error / Empty / Content

Для data-driven компонентов рекомендуется явно моделировать основные состояния:

```text
loading
error
empty
content
```

Например:

```svelte
{#if loading}
    <Loading />
{:else if error}
    <Alert />
{:else if items.length === 0}
    <EmptyState />
{:else}
    <Table />
{/if}
```

Порядок может отличаться, если этого требует конкретная логика.

Главное — состояния должны быть взаимно понятны пользователю.

---

# 52. Refreshing

Не следует всегда заменять существующий контент на полный loading screen.

Если пользователь уже видит данные и выполняется refresh:

```text
existing content
+
subtle loading indication
```

часто лучше, чем:

```text
existing content
→ blank screen
→ spinner
→ content
```

Это особенно важно для таблиц и больших data views.

---

# 53. Alerts

`Alert` используется для сообщений, которые пользователь должен заметить.

Типы:

```text
info
success
warning
error
```

Alert не должен использоваться как универсальный контейнер для любого текста.

Для field validation используется field-level error.

Для временных сообщений используется центр уведомлений.

---

# 54. Error Presentation

Ошибки операций и загрузки поступают в общий центр уведомлений. Поля и экраны продолжают показывать состояние ввода, загрузки, отсутствия данных и доступность действий.

Пример:

```text
Field validation
→ рядом с Field

операция сохранения
→ всплывающее уведомление

ошибка загрузки страницы
→ всплывающее уведомление и состояние страницы
```

---

# 55. Notifications

Всплывающие карточки и история используют `NotificationCenter`. Пассивное сообщение получает таймер по типу. Подтверждение, ввод и выбор действия предоставляют кнопки и ждут ответа. Настройки показа и истории находятся в разделе «Сообщения». [Интерфейс](interface.md#сообщения)

Не следует создавать:

```text
alert()
custom toast
temporary div
```

для одной и той же задачи в разных местах.

---

# 56. Visual Hierarchy

Каждая страница должна иметь понятную визуальную иерархию:

```text
Page title
 ↓
Section
 ↓
Content
 ↓
Secondary information
```

Не следует использовать одинаковый визуальный вес для:

* primary action;
* secondary action;
* informational text;
* destructive action.

---

# 57. Primary и Destructive Actions

На странице должен быть понятный primary action.

Destructive actions должны визуально отличаться и, если действие необратимо, требовать дополнительного подтверждения.

Например:

```text
Save
Cancel
Delete
```

не должны выглядеть как три одинаковые кнопки.

---

# 58. Modal Confirmation

Для потенциально разрушительных действий:

```text
Delete
Reset
Overwrite
Remove
```

необходимо определить, требуется ли подтверждение.

Подтверждение должно ясно описывать:

* что произойдёт;
* какой объект будет затронут;
* какое действие является destructive.

Плохо:

```text
Are you sure?
```

Предпочтительно:

```text
Delete sample "ABC-123"?

This action cannot be undone.
```

---

# 59. Data Visualization

Если визуальное представление зависит от данных, допускается использование вычисляемых значений:

```text
computedColor
computedWidth
computedPosition
```

Но общая визуальная система должна по-прежнему использовать design tokens там, где это возможно.

Например:

```text
semantic status color
```

должен использовать token.

А:

```text
allele-specific visualization color
```

может вычисляться динамически.

---

# 60. Не создавать новые визуальные системы

Перед созданием нового:

```text
button
card
alert
badge
input
modal
```

необходимо проверить существующий UI-kit.

Если похожий компонент уже существует:

1. использовать его;
2. расширить его, если изменение действительно универсально;
3. создать отдельный компонент только при отличии в поведении/семантике.

---

# 61. PR Checklist

Перед созданием PR необходимо проверить:

### Design

* [ ] Используются существующие design tokens.
* [ ] Нет случайных цветов.
* [ ] Нет случайных spacing values.
* [ ] Типографика соответствует системе.
* [ ] Нет дублирующих visual patterns.

### Components

* [ ] Компонент имеет одну понятную ответственность.
* [ ] Нет ненужного wrapper-компонента.
* [ ] Нет чрезмерно универсального API.
* [ ] Generic UI не зависит от domain logic.
* [ ] Feature logic находится в feature layer.

### State

* [ ] У каждого state есть один владелец.
* [ ] Derived state не хранится без необходимости.
* [ ] Server state отделён от UI state.
* [ ] Loading/error/empty состояния определены.

### Forms

* [ ] У каждого control есть accessible label.
* [ ] Validation отображается понятно.
* [ ] `aria-invalid` используется при необходимости.
* [ ] `aria-describedby` связывает hint/error с control.
* [ ] Disabled state имеет понятную причину.

### Accessibility

* [ ] Интерактивные элементы доступны с клавиатуры.
* [ ] Icon buttons имеют `aria-label`.
* [ ] Focus видим.
* [ ] Modal корректно управляет focus.
* [ ] Tabs имеют корректную семантику.
* [ ] Custom Select поддерживает keyboard interaction.

### Layout

* [ ] Overflow определён явно.
* [ ] Нет случайного page-level horizontal scroll.
* [ ] Flex/grid containers используют `min-height: 0`, где необходимо.
* [ ] Responsive behavior определён.
* [ ] Минимальный viewport/window size понятен.

### CSS

* [ ] Нет hardcoded значений там, где есть token.
* [ ] Inline style используется только для действительно dynamic values.
* [ ] Local CSS не дублирует глобальный UI-kit.
* [ ] Нет нового visual pattern без причины.

---

# 62. Правила для новых компонентов

Перед добавлением нового компонента необходимо ответить на вопросы:

### 1. Почему нужен компонент?

```text
Повторяется?
Есть поведение?
Есть accessibility-логика?
Есть самостоятельная ответственность?
```

### 2. Где он должен находиться?

```text
ui/
feature/
page/
```

### 3. Кто владеет его state?

### 4. Какие props являются частью публичного API?

### 5. Как выглядит loading state?

### 6. Как выглядит empty state?

### 7. Как выглядит error state?

### 8. Как компонент работает с keyboard?

### 9. Как компонент ведёт себя на узком экране?

### 10. Можно ли решить задачу существующим компонентом?

Если на эти вопросы нет ясного ответа, компонент ещё недостаточно спроектирован.

---

# 63. Принцип минимального API

Публичный API компонента должен быть минимальным.

Предпочтительно:

```text
Button
 ├── variant
 ├── size
 ├── disabled
 └── loading
```

вместо:

```text
Button
 ├── variant
 ├── size
 ├── color
 ├── background
 ├── border
 ├── radius
 ├── padding
 ├── margin
 ├── fontSize
 ├── ...
```

UI-kit должен контролировать визуальную систему, а не предоставлять пользователю возможность вручную собрать любой CSS.

---

# 64. Exceptions

Исключения допустимы, если они объяснимы.

Например:

```text
dynamic visualization
domain-specific layout
specialized table
platform-specific behavior
```

Но исключение должно быть локальным и не создавать альтернативную систему.

Принцип:

> Исключение допустимо. Невидимое правило — нет.

---

# 65. Связь с Error Handling

UI-kit и error-handling должны работать совместно.

Поток:

```text
Rust
 ↓
CoreError
 ↓
ApiError
 ↓
HTTP JSON
 ↓
ApiCallError
 ↓
translateError
 ↓
UI state
 ↓
Alert / Field Error / Page Error
```

UI не должен самостоятельно решать, является ли ошибка:

```text
database error
network error
validation error
internal error
```

Эта информация приходит через структурированный error contract.

UI отвечает за presentation.

---

# 66. Главный принцип архитектуры

В ExprodesR необходимо разделять:

```text
Data
 ↓
State
 ↓
Behavior
 ↓
Presentation
```

Компонент должен по возможности иметь одну основную роль.

Например:

```text
API
 ↓
Feature state
 ↓
Feature component
 ↓
UI component
 ↓
CSS / Design tokens
```

---

# 67. Что является нарушением UI-kit

Нарушением считаются:

* новый цвет без необходимости;
* новый spacing без необходимости;
* дублирующий Button/Card/Input;
* `div` вместо семантического `button`;
* интерактивный компонент без keyboard support;
* icon button без accessible name;
* modal без focus management;
* custom select без keyboard support;
* UI-компонент, знающий о domain model;
* дублирование server state и UI state;
* отображение технической ошибки пользователю;
* случайный `overflow: hidden`;
* page-level horizontal scroll из-за одной таблицы;
* giant `.svelte` component с несколькими независимыми ответственностями;
* universal component с чрезмерным количеством props;
* hardcoded visual values при наличии design token.

---

# 68. Итоговая модель

UI ExprodesR должен следовать следующей структуре:

```text
                    ┌─────────────────┐
                    │      Page       │
                    │ orchestration   │
                    └────────┬────────┘
                             │
                             ▼
                    ┌─────────────────┐
                    │    Feature      │
                    │ domain-specific │
                    └────────┬────────┘
                             │
                             ▼
                    ┌─────────────────┐
                    │       UI        │
                    │ generic         │
                    │ accessible      │
                    └────────┬────────┘
                             │
                             ▼
                    ┌─────────────────┐
                    │  Design Tokens  │
                    │ CSS / theme     │
                    └─────────────────┘
```

Состояния:

```text
Server State
     │
     ▼
Feature State
     │
     ├── loading
     ├── empty
     ├── error
     └── content
             │
             ▼
        UI Components
```

Ошибки:

```text
CoreError
    ↓
ApiError
    ↓
ApiCallError
    ↓
translateError
    ↓
localized UI
```

---

# 69. Главные правила проекта

Если необходимо быстро проверить решение, достаточно помнить следующие правила:

1. **Используй существующий UI-kit прежде чем создавать новый UI.**
2. **Сначала семантика и поведение, затем CSS.**
3. **Один state — один владелец.**
4. **Не храни то, что можно вычислить.**
5. **Page оркестрирует, Feature решает domain-задачу, UI отображает и обеспечивает взаимодействие.**
6. **UI-компоненты не знают о бизнес-домене.**
7. **Используй native HTML, если он уже решает задачу.**
8. **Все интерактивные элементы должны работать с клавиатуры.**
9. **Accessibility является частью компонента, а не дополнительной задачей.**
10. **Loading, empty, error и content — разные состояния.**
11. **Не показывай пользователю технические ошибки.**
12. **Не добавляй hardcoded visual values, если есть token.**
13. **Inline style допустим для dynamic data-driven values.**
14. **Overflow должен быть осознанным.**
15. **Responsive behavior должен быть определён явно.**
16. **Не создавай abstraction только ради сокращения количества строк.**
17. **Не создавай universal component с чрезмерно сложным API.**
18. **Исключение допустимо, если его причина понятна.**
19. **Новая визуальная система требует обоснования.**
20. **UI должен быть предсказуемым для пользователя и разработчика.**

---

# 70. Финальный принцип

> **UI-kit определяет внешний язык приложения.**
>
> **Svelte-компоненты определяют поведение интерфейса.**
>
> **Feature-компоненты определяют предметную логику.**
>
> **Design tokens определяют визуальную консистентность.**
>
> **Accessibility является частью контракта компонента.**
>
> **State имеет одного владельца.**
>
> **Ошибки остаются структурированными до момента presentation.**
>
> **Новый компонент создаётся только тогда, когда он добавляет архитектурную ценность.**

Главная цель UI-kit — не сделать код максимально абстрактным.

Главная цель:

> **сделать интерфейс ExprodesR единым, предсказуемым, доступным и простым для дальнейшего развития.**
