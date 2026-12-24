# Этап А · Две концепции рабочего окна ТАУ-4

**На выбор владельцу продукта.** Откройте [галерею](index.html) локально в браузере или выберите пару PNG ниже. Переключатели над снимками меняют только просмотр. Рабочие окна статичны.

| А1 · Параметры | А2 · Сравнение |
|---|---|
| ![А1, пять кривых](images/input-nyquist-1280-ru-light.png) | ![А2, пять кривых](images/plot-nyquist-1280-ru-light.png) |
| ![А1, переходный процесс](images/input-step-1280-ru-dark.png) | ![А2, переходный процесс](images/plot-step-1280-ru-dark.png) |

**Рекомендую А2 для следующего этапа.** При 1280×640 исследованию достаётся 836 точек по ширине вместо 620. У Найквиста на светлом русском кадре внутренняя рамка сетки занимает 740×375 против 524×313. Одновременно видны схема, изменяемое A, обе величины запаса и пять строк сравнения с выводом об устойчивости. Цвет, штрих и знак совпадают в строке и на графике. Внизу находятся подробные значения выбранной серии.

Цена такого выбора — для доступа к остальным параметрам W потребуется раскрыть свойства. В А1 формула, K, τ, T₁ и T₂ видны постоянно. При частой ручной правке нескольких полей подряд стоит предпочесть А1. На широком экране дополнительно открыты параметры R и настройки исследования. Решение о структуре и клавишах остаётся за владельцем.

## Что сравнивать

- **Найквист.** Пять закреплённых кривых. Выбрана τ = 0,1755 с. На каждой по шесть заданных отметок. В центре внимания критическая точка и частота среза. В А1 отдельная легенда и поля ввода частот, в А2 образцы линий и маркеры входят в таблицу.
- **Переходный процесс.** Одни и те же пять коэффициентов усиления, выбран K = 2,03698. Крупно показаны первые 12 с из 40 с записи. Показатели относятся к полным данным. Полоса ±5 %, отметки пика и времени регулирования относятся к выбранной серии.
- **Анализ.** Открыт список всех 12 видов, выбран вид «Нули и полюсы». В А2 на малой высоте часть показателей вынесена в нижнюю строку. Список занимает место таблицы, высота графика сохраняется.
- **Длинные подписи.** Удлинены одновременно имя файла и заголовок исследования. Заголовок допускает вторую строку. Инструменты графика собраны под «⋯».
- **Ошибка.** В черновике A набрано «0,17x». Пояснение помещается под полем. Сравнение относится к последнему принятому значению 0,1755.
- **Устарело.** Введено 0,351, показан предыдущий результат для 0,1755. Есть пометки на вкладке, графике, в сравнении и строке состояния.

## Основа и границы

[Согласованное направление](../../redesign-proposal.md) и [границы работы](../../../architecture/ui-boundary.md). Рассматриваются две возможные перемены компоновки 3.2–3.4. В А2 меню свёрнуто, исследования расположены вертикально, а схема, значение и таблица находятся справа. В обоих вариантах вместо нескольких рядов «Анализа» показан единый список. Ширина и сворачивание колонок, общая выбранная серия, таблица сравнения, презентация считаются возможностями будущего каркаса. Здесь показаны их места. Изменений программы и клавиш нет.

Источники точек и отметок — [семейство с запаздыванием](../../../../app/contract/samples/uc-04.json) и [семейство с переменным K](../../../../app/contract/samples/uc-05.json). Модель и строки для пары создаются из одного набора в `scenes.cjs`. Зафиксированы демонстрационные подписи по стенду и [контрольным таблицам](../../../requirements/use-cases.md). Числа и формат подписей в программе предоставляет слой представления. Внутренние обозначения проверочных сценариев не выводятся в окне.

[Правила для ядра](labels.md) охватывают приоритеты, отступы, выноски и нехватку места. Файл `figure.cjs` проецирует точки на рамку статичной иллюстрации с заранее заданными делениями и выносками. Это не реализация расстановки для программы. Координаты окна и файла будет выдавать ядро.

Оформление использует [токены 3.4](../../tokens/tokens.css) и локальные значения в `layout.css`. Крупнее сделаны названия областей, значения и подписи графика. В тёмной теме у знака корней и его образца взят цвет третьей дополнительной кривой для читаемости. Векторные значки и схема нарисованы специально для этих кадров. Для фигур приложен оригинальный Noto Sans Regular 2.015 с [OFL](fonts/OFL.txt) и [журналом](fonts/FONTLOG.txt) из коммита cdb20f9. Он нужен для независимой сборки от 8c74845 до включения шрифтов в основную ветку.

## Что понадобится при переходе к прототипу

| Кому | Данные или команда | Зачем |
|---|---|---|
| Каркас | Ширины, состояние свёртки, раскрытие свойств, восстановление фокуса, режим презентации | При узком окне сохранить схему и возможность ввода |
| Слой представления | Устойчивый идентификатор серии и единое выделение кривой, образца и строки. Команды выбора, закрепления, снятия закрепления и открытия сравнения | Отличать выбранную, текущую и закреплённые версии даже при равных A |
| Слой представления | Снимок параметров результата отдельно от черновика и принятого варианта. Для каждой строки готовые подписи, числа, единицы, вывод об устойчивости и причины пропусков | Показывать устаревшие данные без смешивания версий |
| Каркас и слой представления | Доступность команд, содержимое компактной панели, короткие и полные подписи, фокус после раскрытия | Не потерять команды при переносе в меню |
| Ядро и контракт | Готовая разметка отметок, соответствие серии, границы недостоверных участков, выносной блок, образец экспорта | Проверить совпадение окна и файла |

## Воспроизведение

Требуется Node из `app/.nvmrc` и установленный в `app` набор по замку, включая браузер Playwright Chromium Headless Shell. Новых зависимостей нет. Из корня репозитория в Windows выполните команды ниже.

```powershell
node docs/design/mockups/3.5-a/render.cjs
node docs/design/mockups/3.5-a/render.cjs --check
```

Первая команда перезаписывает 144 макета. Вторая повторяет построение в памяти при плотностях 100, 150 и 200 % без записи PNG. Проверяются размеры окна и панелей, переполнение, минимальная высота диаграммы и ширина исследования, кегль, контраст текста HTML, размеры изображённых команд и пересечения текстов SVG диаграммы. Проверка не доказывает читаемость всех выносок поверх произвольных данных. Ручная приёмка показанных кадров остаётся обязательной.

Шесть файлов `base-*.png` — снимки исходного стенда на 8c74845. Для повторения после `npm run build:dev` в папке `app` запустить `npm run preview:dev` и в безоконном Chromium снять `/states.html?bare&id=special-held&lang=ru&theme=light` после `data-ready=true` и загрузки шрифтов, повторить для dark и hc при обоих размерах. Это ориентир до редизайна. На стенде выбрано A = 0,702, в обоих макетах A = 0,1755.

## Все пары снимков

В каждой ячейке первая ссылка открывает А1, вторая — А2. Все изображения в исходном размере.

### Найквист

| Размер и язык | Светлая | Тёмная | Высокий контраст |
|---|---|---|---|
| 1280×640 RU | [А1](images/input-nyquist-1280-ru-light.png) · [А2](images/plot-nyquist-1280-ru-light.png) | [А1](images/input-nyquist-1280-ru-dark.png) · [А2](images/plot-nyquist-1280-ru-dark.png) | [А1](images/input-nyquist-1280-ru-hc.png) · [А2](images/plot-nyquist-1280-ru-hc.png) |
| 1280×640 EN | [А1](images/input-nyquist-1280-en-light.png) · [А2](images/plot-nyquist-1280-en-light.png) | [А1](images/input-nyquist-1280-en-dark.png) · [А2](images/plot-nyquist-1280-en-dark.png) | [А1](images/input-nyquist-1280-en-hc.png) · [А2](images/plot-nyquist-1280-en-hc.png) |
| 1920×1080 RU | [А1](images/input-nyquist-1920-ru-light.png) · [А2](images/plot-nyquist-1920-ru-light.png) | [А1](images/input-nyquist-1920-ru-dark.png) · [А2](images/plot-nyquist-1920-ru-dark.png) | [А1](images/input-nyquist-1920-ru-hc.png) · [А2](images/plot-nyquist-1920-ru-hc.png) |
| 1920×1080 EN | [А1](images/input-nyquist-1920-en-light.png) · [А2](images/plot-nyquist-1920-en-light.png) | [А1](images/input-nyquist-1920-en-dark.png) · [А2](images/plot-nyquist-1920-en-dark.png) | [А1](images/input-nyquist-1920-en-hc.png) · [А2](images/plot-nyquist-1920-en-hc.png) |

### Переходный процесс

| Размер и язык | Светлая | Тёмная | Высокий контраст |
|---|---|---|---|
| 1280×640 RU | [А1](images/input-step-1280-ru-light.png) · [А2](images/plot-step-1280-ru-light.png) | [А1](images/input-step-1280-ru-dark.png) · [А2](images/plot-step-1280-ru-dark.png) | [А1](images/input-step-1280-ru-hc.png) · [А2](images/plot-step-1280-ru-hc.png) |
| 1280×640 EN | [А1](images/input-step-1280-en-light.png) · [А2](images/plot-step-1280-en-light.png) | [А1](images/input-step-1280-en-dark.png) · [А2](images/plot-step-1280-en-dark.png) | [А1](images/input-step-1280-en-hc.png) · [А2](images/plot-step-1280-en-hc.png) |
| 1920×1080 RU | [А1](images/input-step-1920-ru-light.png) · [А2](images/plot-step-1920-ru-light.png) | [А1](images/input-step-1920-ru-dark.png) · [А2](images/plot-step-1920-ru-dark.png) | [А1](images/input-step-1920-ru-hc.png) · [А2](images/plot-step-1920-ru-hc.png) |
| 1920×1080 EN | [А1](images/input-step-1920-en-light.png) · [А2](images/plot-step-1920-en-light.png) | [А1](images/input-step-1920-en-dark.png) · [А2](images/plot-step-1920-en-dark.png) | [А1](images/input-step-1920-en-hc.png) · [А2](images/plot-step-1920-en-hc.png) |

### Анализ

| Размер и язык | Светлая | Тёмная | Высокий контраст |
|---|---|---|---|
| 1280×640 RU | [А1](images/input-analysis-1280-ru-light.png) · [А2](images/plot-analysis-1280-ru-light.png) | [А1](images/input-analysis-1280-ru-dark.png) · [А2](images/plot-analysis-1280-ru-dark.png) | [А1](images/input-analysis-1280-ru-hc.png) · [А2](images/plot-analysis-1280-ru-hc.png) |
| 1280×640 EN | [А1](images/input-analysis-1280-en-light.png) · [А2](images/plot-analysis-1280-en-light.png) | [А1](images/input-analysis-1280-en-dark.png) · [А2](images/plot-analysis-1280-en-dark.png) | [А1](images/input-analysis-1280-en-hc.png) · [А2](images/plot-analysis-1280-en-hc.png) |
| 1920×1080 RU | [А1](images/input-analysis-1920-ru-light.png) · [А2](images/plot-analysis-1920-ru-light.png) | [А1](images/input-analysis-1920-ru-dark.png) · [А2](images/plot-analysis-1920-ru-dark.png) | [А1](images/input-analysis-1920-ru-hc.png) · [А2](images/plot-analysis-1920-ru-hc.png) |
| 1920×1080 EN | [А1](images/input-analysis-1920-en-light.png) · [А2](images/plot-analysis-1920-en-light.png) | [А1](images/input-analysis-1920-en-dark.png) · [А2](images/plot-analysis-1920-en-dark.png) | [А1](images/input-analysis-1920-en-hc.png) · [А2](images/plot-analysis-1920-en-hc.png) |

### Длинные подписи

| Размер и язык | Светлая | Тёмная | Высокий контраст |
|---|---|---|---|
| 1280×640 RU | [А1](images/input-long-1280-ru-light.png) · [А2](images/plot-long-1280-ru-light.png) | [А1](images/input-long-1280-ru-dark.png) · [А2](images/plot-long-1280-ru-dark.png) | [А1](images/input-long-1280-ru-hc.png) · [А2](images/plot-long-1280-ru-hc.png) |
| 1280×640 EN | [А1](images/input-long-1280-en-light.png) · [А2](images/plot-long-1280-en-light.png) | [А1](images/input-long-1280-en-dark.png) · [А2](images/plot-long-1280-en-dark.png) | [А1](images/input-long-1280-en-hc.png) · [А2](images/plot-long-1280-en-hc.png) |
| 1920×1080 RU | [А1](images/input-long-1920-ru-light.png) · [А2](images/plot-long-1920-ru-light.png) | [А1](images/input-long-1920-ru-dark.png) · [А2](images/plot-long-1920-ru-dark.png) | [А1](images/input-long-1920-ru-hc.png) · [А2](images/plot-long-1920-ru-hc.png) |
| 1920×1080 EN | [А1](images/input-long-1920-en-light.png) · [А2](images/plot-long-1920-en-light.png) | [А1](images/input-long-1920-en-dark.png) · [А2](images/plot-long-1920-en-dark.png) | [А1](images/input-long-1920-en-hc.png) · [А2](images/plot-long-1920-en-hc.png) |

### Ошибка ввода

| Размер и язык | Светлая | Тёмная | Высокий контраст |
|---|---|---|---|
| 1280×640 RU | [А1](images/input-error-1280-ru-light.png) · [А2](images/plot-error-1280-ru-light.png) | [А1](images/input-error-1280-ru-dark.png) · [А2](images/plot-error-1280-ru-dark.png) | [А1](images/input-error-1280-ru-hc.png) · [А2](images/plot-error-1280-ru-hc.png) |
| 1280×640 EN | [А1](images/input-error-1280-en-light.png) · [А2](images/plot-error-1280-en-light.png) | [А1](images/input-error-1280-en-dark.png) · [А2](images/plot-error-1280-en-dark.png) | [А1](images/input-error-1280-en-hc.png) · [А2](images/plot-error-1280-en-hc.png) |
| 1920×1080 RU | [А1](images/input-error-1920-ru-light.png) · [А2](images/plot-error-1920-ru-light.png) | [А1](images/input-error-1920-ru-dark.png) · [А2](images/plot-error-1920-ru-dark.png) | [А1](images/input-error-1920-ru-hc.png) · [А2](images/plot-error-1920-ru-hc.png) |
| 1920×1080 EN | [А1](images/input-error-1920-en-light.png) · [А2](images/plot-error-1920-en-light.png) | [А1](images/input-error-1920-en-dark.png) · [А2](images/plot-error-1920-en-dark.png) | [А1](images/input-error-1920-en-hc.png) · [А2](images/plot-error-1920-en-hc.png) |

### Устаревший результат

| Размер и язык | Светлая | Тёмная | Высокий контраст |
|---|---|---|---|
| 1280×640 RU | [А1](images/input-stale-1280-ru-light.png) · [А2](images/plot-stale-1280-ru-light.png) | [А1](images/input-stale-1280-ru-dark.png) · [А2](images/plot-stale-1280-ru-dark.png) | [А1](images/input-stale-1280-ru-hc.png) · [А2](images/plot-stale-1280-ru-hc.png) |
| 1280×640 EN | [А1](images/input-stale-1280-en-light.png) · [А2](images/plot-stale-1280-en-light.png) | [А1](images/input-stale-1280-en-dark.png) · [А2](images/plot-stale-1280-en-dark.png) | [А1](images/input-stale-1280-en-hc.png) · [А2](images/plot-stale-1280-en-hc.png) |
| 1920×1080 RU | [А1](images/input-stale-1920-ru-light.png) · [А2](images/plot-stale-1920-ru-light.png) | [А1](images/input-stale-1920-ru-dark.png) · [А2](images/plot-stale-1920-ru-dark.png) | [А1](images/input-stale-1920-ru-hc.png) · [А2](images/plot-stale-1920-ru-hc.png) |
| 1920×1080 EN | [А1](images/input-stale-1920-en-light.png) · [А2](images/plot-stale-1920-en-light.png) | [А1](images/input-stale-1920-en-dark.png) · [А2](images/plot-stale-1920-en-dark.png) | [А1](images/input-stale-1920-en-hc.png) · [А2](images/plot-stale-1920-en-hc.png) |
