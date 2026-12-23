# Граница для Astra 6.3: вид интерфейса

| | |
|---|---|
| Для кого | Модель Astra 6.3, которая доделывает визуальную часть, и её ревьюер |
| Версия | 0.3 от 23.12.2026: доработка по [RV-4.1b-1](../reviews/RV-4.1b-1.md) и [RV-4.1b-2](../reviews/RV-4.1b-2.md) |
| Читать вместе с | [HANDOFF-visual.md](../design/HANDOFF-visual.md) — что по виду готово и осталось; [3.2-ia.md](../design/3.2-ia.md) — что где лежит; [3.4-design-system.md](../design/3.4-design-system.md) — токены и компоненты |
| Почему так | [arc42.md](arc42.md), [ADR-0004](../adr/ADR-0004.md), [ADR-0005](../adr/ADR-0005.md) — читать, только если правила ниже мешают |

**Коротко.** Astra владеет видом: `app/ui` и дизайн-документами. На вход она получает готовые данные слоя `view` на образцах ответов ядра. Считать, писать файлы и менять типы ей не нужно.

**Когда начинать.** Папку `app/`, витрину, подставное ядро и команды раздела 4 делает исполнитель каркаса 4.3 — до передачи. До этого открыты только 3.4 (второй круг ревью) и прототип 3.5 на макетах `docs/design/mockups`.

## 1. Чьи файлы

| Путь | Astra | Что там |
|---|---|---|
| `app/ui/**` | **Владеет** | Компоненты Svelte, раскладка, стили, значки, фокус, рисование Canvas (`app/ui/plot`) |
| `docs/design/**`, кроме строки ниже | **Владеет** | Токены, макеты, аудит, документы 3.3–3.5. Группы `print`, `curve-style`, `plot` в `tokens.json` задают и вид рисунка в файле |
| `docs/design/3.1-analysis.md`, `3.2-ia.md`, `HANDOFF-visual.md` | Читает, правка — через просьбу | Принятая структура окна и клавиши |
| `app/tests/visual/**` | **Владеет** | Снимки и эталоны вида |
| `app/i18n/ru.json`, `en.json` | Добавляет и правит подписи | Имена ключей не переименовывать: на них ссылается код |
| `app/i18n/msg.*.json`, `catalog.json` | Предлагает правку текста | Состав сообщений задаёт каталог MSG в FR |
| `app/view/**`, `app/plot/**`, `app/contract/**` | Читает | Модели вкладок, команды, геометрия; типы из Rust и образцы ответов |
| `app/session/**`, `app/core-host/**`, `app/shell/**`, `app/web/**` | Не трогает | Состояние, диспетчер, Electron, файлы |
| `app/dev/**` | Запускает, не правит | Подставные ядро и сеанс, витрина. Новый компонент в витрину — просьбой |
| `crates/**`, `docs/math/**`, `fixtures/**`, `schemas/**` | Не трогает | Ядро и эталоны, в том числе рисунок для отчёта |

**Не хватает данных, команды или другой расстановки подписей** — не обходить. Записать просьбу в список сдачи: «вид X, поле Y, зачем». До ответа в компоненте стоит явная заглушка.

## 2. Что приходит

### 2.1. Как компонент узнаёт об изменениях
Слой `view` отдаёт объекты с методом `subscribe` — это [договор хранилищ Svelte](https://svelte.dev/docs/svelte/stores), самого Svelte `view` не импортирует. Компонент подписывается через `$` и перерисовывается сам; менять модель нельзя.

```svelte
<script lang="ts">
  import { useTab, t, fmt } from '../view';
  const tab = useTab('freq');          // { subscribe }, внутри TabModel
</script>

{#if $tab.status === 'error'}
  <ProblemBox problem={$tab.problem} />
{:else}
  <SettingsBar fields={$tab.settings} />
  <PlotCanvas plot={$tab.plot} stale={$tab.status === 'stale'} />
{/if}
```

### 2.2. Модели

```ts
type Key = keyof typeof import('../i18n/ru.json');      // ключ подписи
type FieldCheck = { ok: true } | { ok: false; problem: Problem; char?: number };

interface TabModel {
  id: 'system' | 'roots' | 'routh' | 'freq' | 'process' | 'minimum' | 'analysis';
  status: 'empty' | 'computing' | 'ready' | 'stale' | 'partial' | 'error';
  progress?: { done: number; total: number };
  problem?: Problem;                 // показать на месте диаграммы
  settings: FieldModel[];            // полоса настроек, порядок важен
  views: { id: string; label: Key }[]; activeView: string;
  plot?: PlotModel; table?: TableModel;
}
interface FieldModel {
  id: string; label: Key; hint: Key; unit?: Unit;
  kind: 'number' | 'letterOrNumber' | 'choice' | 'switch' | 'formula';
  text: string;                      // принятое значение
  choices?: { value: string; label: Key }[];
  check(draft: string): FieldCheck;  // правило из ядра, отвечает сразу
  commit(draft: string): void;
  disabled: boolean;
}
interface SchemeModel {
  order: 'R' | 'N'; selected: Position | null; locked: boolean;
  blocks: { position: Position; type: number; caption: string; formula: MathNode;
            letters: Letter[]; delay: boolean; problem?: Problem }[];
  flags: { NL: boolean; NG: boolean };
}
interface PropertiesModel {          // «Свойства звена», 3.2, раздел 3.2
  position: Position; role: Key; locked: boolean;
  type: number;
  types: { type: number; name: Key; formula: MathNode; icon: string }[];
  chooseType(type: number): void;
  formula: MathNode; drawing?: PlotModel;      // характеристика N
  params: (FieldModel & { group?: 'num' | 'den'; slider?: SliderModel })[];
  reduced?: { formula: MathNode; num: number; den: number; delay: Value | null }
          | { problem: Problem; char?: number };              // тип 21, при вводе
}
interface ValuesModel {              // «Значения», 3.2, раздел 3.3
  letters: { letter: Letter; field: FieldModel; usedIn: string[];   // «W: K», «R: T»
             scope: 'all' | 'process'; slider?: SliderModel;
             accepted: boolean }[];  // только что принято с годографа или из Рауса
}
interface SliderModel {
  open: boolean; from: FieldModel; to: FieldModel;
  position: number; steps: number;   // 0…200
  start(): void; move(position: number): void; end(): void;   // один жест
  revert(): void;                    // «Вернуть»
  problem?: Problem; outside: boolean;
}
interface StartModel {               // стартовый экран, 3.2, раздел 3.11
  recent: { id: number; name: string; path: string }[];       // в переносном режиме пусто
  examples: { id: string; title: Key; note: Key }[];
  drafts: { id: string; name: string | null; time: string; open(): void; remove(): void }[];
  open(what: { recent: number } | { example: string }): void; // «Новый» и «Открыть…» — команды
}
type DialogModel =
  | { kind: 'message'; msg: MsgCode; args: Problem['args']; buttons: { label: Key; run(): void }[] }
  | { kind: 'form'; title: Key; fields: FieldModel[]; problem?: Problem; ok(): void; cancel(): void }
  | { kind: 'page'; preview: string; fields: FieldModel[]; problem?: Problem;   // blob: SVG листа
      ok(): void; cancel(): void }                            // расположение рисунка на листе
  | { kind: 'about' | 'keys'; close(): void };
interface IndicatorsModel {
  sections: { tab: TabModel['id']; title: Key; held: boolean; stale: boolean;
              columns: { id: IndicatorId; label: Key; info: Key }[];
              rows: { curve: CurveStyle; caption: string; current: boolean;
                      cells: { value: Value | null; reason?: Problem; goTo?: () => void }[] }[] }[];
}
interface StatusModel {
  file: { name: string; path?: string; unsaved?: Problem };
  stability: { order: number; state: 'stable' | 'border' | 'unstable' | 'unknown'; right: number } | null;
  openAt: { nyquist: 'h' | 'x'; bode: 'h' | 'x' };
  mode: 'main' | 'compat11'; pade: number;
  jobs: { label: Key; progress?: { done: number; total: number }; stop(): void }[];
  notices: { id: number; kind: 'info' | 'ok' | 'warn' | 'error'; problem?: Problem; label?: Key; actions: CommandId[] }[];
}
interface TableModel {
  columns: { label: string; align: 'left' | 'right' }[];
  rows: { cells: string[]; hints?: (Key | null)[]; current?: boolean }[];
  select?(row: number, column: number): void;
}
interface PlotModel {                // всё в логических точках поля
  frame: { width: number; height: number };
  xTicks: Tick[]; yTicks: Tick[][];  // { at, label }: подпись уже строка
  axisNames: Rich[];
  curves: { style: CurveStyle; lines: Float32Array[]; markers: Float32Array }[];
  labels: { x: number; y: number; text: Rich; leader?: [number, number] }[];
  marks: { kind: MarkKind; x: number; y: number }[];
  guides: { kind: GuideKind; line: Float32Array }[];
  cursors: { x: number; y: number; text: string }[];
  drawnPoints: number;               // сколько точек осталось после прореживания
}
interface CurveStyle { role: CurveRole; index: number }   // по ним — токены цвета, штриха, маркера
```

Остальные имена (`Problem`, `Value`, `MathNode`, `Unit`, `MarkKind`…) — из `app/contract`, [ADR-0004](../adr/ADR-0004.md). Уточнять модели `view` может исполнитель 4.3; тогда он правит и этот раздел.

### 2.3. Команды и фокус
- Всё, что делает пользователь, — команда из реестра: `commands.run('letters.accept')`. У команды есть ключ подписи, клавиша, доступность и тема справки. Меню, панель, палитра и подсказки строятся **из реестра**.
- Клавиши раздаёт `view`. Компонент сообщает только область в фокусе: `scheme`, `properties`, `values`, `tabs`, `settings`, `plot`, `table`, `indicators`, `menu`, `dialog`.
- На macOS меню рисует система из того же реестра, полоса меню окна там скрыта.
- **Диалоги** — четыре вида `DialogModel`. `message` — все вопросы MSG одним компонентом. `form` — параметры счёта, семейство по A, выбор области, вывод таблицы, экспорт рисунка, сохранение кривых, настройки. `page` — расположение рисунка на листе. Ещё «О программе» и клавиши. Системные «Открыть» и «Сохранить» рисует ОС.

### 2.4. Диаграмма
- Ломаные приходят прорежёнными и разорванными на пустых точках. Astra решает, чем их рисовать.
- **Места подписей и маркеров считает ядро** одним алгоритмом для окна и файла. Размер текста ядро берёт из файла Noto Sans, поэтому **подписи на поле диаграммы рисуются только этим шрифтом** (токен `font.family.figure`), остальной интерфейс — системным. Astra задаёт токенами шрифт, отступы, длину выноски, шаг маркеров и их вид. Не нравится место — просьба в список, а не свой сдвиг.
- Деления и подписи приходят строками, свои не строить.
- Жесты передаются в `plot`, новую модель он присылает сам. Координаты — логические точки от левого верхнего угла поля:

```ts
interface PlotInput {
  resize(width: number, height: number): void;
  wheel(x: number, y: number, steps: number): void;                  // + к себе
  drag(phase: 'start' | 'move' | 'end' | 'cancel', x: number, y: number,
       mode: 'pan' | 'box'): void;                                   // рамка меньше 4 точек — щелчок
  click(x: number, y: number, add: boolean): void;                   // add — второй маркер
  key(key: 'left' | 'right' | 'up' | 'down', byPixel: boolean): void;
}
```

  «Масштаб назад», «Исходный масштаб», «Курсор на ωс» — команды реестра.

### 2.5. Числа, формулы, слова
- Число — строка из `fmt(value)`. Под курсором, в делениях и таблицах строки уже готовы.
- Нет значения — показать `reason`, а не прочерк без объяснения и не 0.
- Формула — `<Formula node={…}/>`: компонент 4.3 сам переводит дерево в KaTeX. Astra задаёт размер и цвет.
- Слова — только `t('ключ')`. Индексы и греческие буквы — `<RichText value={…}/>`.
- Имя файла, название варианта, кусок формулы — чужой текст: только как текст.

## 3. Чего менять нельзя
1. **Не считать.** В `app/ui` нет арифметики над результатами, `toFixed`, `toLocaleString`, `parseFloat` полей, своих делений осей и округлений. Разрешены размеры и координаты элементов.
2. **Не обходить слои.** Нет импорта `electron`, `node:*`, `app/shell`, `app/session`; нет `fetch`, `localStorage`, `window.open`.
3. **Не ослаблять безопасность.** Нет `{@html}`, `innerHTML`, `eval`, внешних ссылок, шрифтов и значков из сети. SVG — только файлом в `app/ui/icons`, без скриптов.
4. **Не менять смысл.** F1–F10 и Esc, порядок проверок Esc, состав вкладок и показателей — [3.2-ia](../design/3.2-ia.md#6-горячие-клавиши).
5. **Держать бюджет 3.2:** окно 1280×640, схема всегда видна, вкладкам не меньше 560.
6. **Различать состояния.** Все шесть `status` видны без цвета. «Устарело» нельзя скрыть: на экране старые числа.
7. **Не копировать ТАУ-3:** вид, значки, снимки, тексты справки.
8. **Не добавлять зависимость** без просьбы: лицензию проверяет CI, размер идёт в сборку.
9. **Не писать цвет и размер числом** — только токен.

Свободно: раскладка внутри областей, компоненты, анимация (с учётом `prefers-reduced-motion`), стиль кривых и подписей, значки, пустые состояния, подсказки.

## 4. Начало работы
Нужны Node и npm. Версия Node закреплена в `app/package.json` и `.nvmrc`; Rust и Electron не нужны.

| Команда (в папке `app`) | Что даёт |
|---|---|
| `npm ci` | Установка по замку |
| `npm run ui` | Страница в браузере на образцах `app/contract/samples`: UC-01…UC-09, RU и EN, три темы. Ядро и сеанс — подставные (`app/dev`): правка поля выбирает подходящий образец |
| `npm run ui:states` | Витрина: каждый компонент во всех состояниях, в том числе ошибка, прервано, устарело, 9 кривых, пустые точки, скачок, 100 000 точек |
| `npm run lint`, `npm run types` | Правила раздела 3 и проверка типов |
| `npm run test:visual` | Снимки в безоконном Chromium, версия закреплена |

**Образцы двух видов,** пометка видна на странице: `recorded` — ответ ядра; `staged` — собран тестом Rust из эталонных чисел в тех же типах, пока расчёт не готов. Для вида разницы нет, руками не правится ни один. Нужен другой случай — просьба в список. Окна на экран пользователя не открывать.

## 5. Как проверять

| Проверка | Порог |
|---|---|
| `lint`, `types` | 0 ошибок |
| `test:visual` | Снимки 1100, 1280×640, 1920; RU и EN; светлая, тёмная, контраст; масштаб 100, 150, 200 %. Отличие — принять осознанно |
| Аудит 3.4: `audit.py --selftest`, `audit.py --md`, `contrast.py --tokens`, `cvd.py` | 0 нарушений; кегль от 12, мишень от 24×24 |
| `build_tokens.py --check` | Три темы с одним набором токенов |
| 100 000 точек на витрине | `drawnPoints` не больше четырёх на точку ширины поля; рисование не обходит `plot` |
| Только клавиатура | UC-04 и UC-05 от начала до конца |
| Пара «окно — SVG» | Те же кривые, отметки и подписи, что в файле ядра |
| `tools/check_fr_map.py`, `tools/check_links.py` | 0 ошибок |

Кадры в секунду (NFR-PRF-002) Astra не мерит: без окна рисование программное, число другое. Их меряет разработчик на своей машине и в срезе 4.6.

## 6. Порядок и сдача
1. До 4.3 — 3.4 и 3.5 на макетах. Код макетов — образец, в продукт целиком не переносится.
2. После 4.3 — токены и компоненты в `app/ui`, затем области: диаграмма, вкладки и полосы, показатели, схема и свойства, сообщения, меню.
3. Срез 4.6 собирается с простым видом и Astra не ждёт. Она заменяет вид, не меняя `view`.

**Ветка** — `feat/<подэтап>-ui-<кратко>`, своя рабочая копия. Коммитит и сливает оркестратор. Ревью — другой агент: ревьюер UX и ревьюер кода ([PROCESS](../PROCESS.md#роли)).

**В сдаче:** изменённые файлы; результаты раздела 5; снимки; список просьб к `view`, `contract` и ядру; отступления от 3.2 и 3.4 с причиной.
