# Ревью RV-2.1-1

| | |
|---|---|
| Подэтап | 2.1. Сравнение стеков, черновик ADR-0001 |
| Раунд | 1 |
| Уровень | 3 (документ) |
| Ревьюер | ревьюер фактов, Claude Opus 5.5 / high |
| Дата | 11.12.2026 |
| Что проверено | `docs/adr/ADR-0001.md` (рабочая копия, не закоммичен) целиком; задание `docs/briefs/2.1.md`; методика `docs/requirements/stack-criteria.md`; факты О1–О5 и часть К1–К14 по первоисточникам в сети (все — 11.12.2026); пересчёт итогов своим скриптом `.scratch/rv-2.1/recalc.py`; `tools/check_links.py` |

## Итог
Доработать. Отсев по О1–О5 в целом верен: ключевые факты S55, S29, S30, S22, S78 подтвердились. Финалисты F и A устойчивы при всех поправках ниже. Но в черновике перевёрнута оценка печати с предпросмотром у F и A. Срок бесплатных исправлений Qt 6.11 противоречит источнику S32. Поэтому вывод «лидер F не меняется ни при одном наборе» не держится: после поправок при наборе «Упор на расчёт» A обходит F.

## Замечания
Чем подтверждать блокирующее или существенное замечание:
- **уровни 1–2** — падающий тест или точный сценарий воспроизведения;
- **уровень 3 (документы)** — цитата с файлом и строкой и источник, который показывает ошибку: план, заметка, код, ГОСТ.

Колонку «Решение оркестратора» заполняет оркестратор: «принято» или «отклонено», с причиной.

| ID | Серьёзность | Где (файл:строка) | Суть | Воспроизведение / источник | Ожидалось | Решение оркестратора |
|---|---|---|---|---|---|---|
| R-2.1-1 | существенное | `ADR-0001.md:51`, `:55`, `:103–104`, `:168`, `:198` | Оценки печати у F и A перевёрнуты. F получил К5 = 5* за `webContents.print` как «штатно» (стр. 55, 103). Но предпросмотра печати в Electron нет, его надо писать самим. У A стоит «своего API печати нет» (стр. 51, 104). При этом WebView2 на Windows штатно открывает окно предпросмотра. А предпросмотр по В-2 обязателен только на Windows. | Electron, issue [#35998](https://github.com/electron/electron/issues/35998), закрыто 13.10.2022 как «not planned», ответ мейнтейнера: «Chromium's print-preview UI is not going to be ported into Electron». Microsoft Learn, [Printing from WebView2 apps](https://learn.microsoft.com/en-us/microsoft-edge/webview2/how-to/print) (обновлено 02.09.2026): `ShowPrintUI` «Opens the WebView2 Print Preview dialog». В [S20](https://www.electronjs.org/docs/latest/api/web-contents) о предпросмотре ни слова. Проверено 11.12.2026. Пересчёт (`recalc.py`): F К5 = 4 и A К5 = 5 дают F 82,2 и A 80,6. Если ещё F К9 = 3 (R-2.1-10), то при «Упор на расчёт» A 80,2 против F 79,2, лидер меняется. Финалисты F и A остаются во всех вариантах | F: К5 не выше 4 (предпросмотр своими силами через `printToPDF`). A: пересмотреть К5 с учётом `ShowPrintUI` на Windows и PDF из ядра на macOS/Linux. Поправить плюсы и минусы A и F (стр. 51, 55). В «Устойчивости» написать: финалисты устойчивы, лидер — нет. В 2.4, п. 2 сравнивать `ShowPrintUI` (WebView2) и свой предпросмотр через `printToPDF` (Electron) | Принять, как в колонке «Ожидалось». |
| R-2.1-2 | существенное | `ADR-0001.md:30`, `:123`; противоречит `:238` | «Бесплатные исправления 6.11 — до 17.03.2027 [S31]». В S31 17.03.2027 — дата «Standard support until», то есть коммерческая поддержка. По S32 бесплатные выпуски выходят только до следующей минорной версии. Qt 6.12.0 вышла 30.09.2026. Значит, Qt 6.11 — единственная ветка с macOS 13 — уже вне обычного бесплатного сопровождения. Стр. 238 черновика сама пересказывает S32 верно, и стр. 30 и 123 с ней спорят | [S32](https://www.qt.io/development/qt-framework/maintenance-periods): «Qt Community Edition releases get Maintenance releases until the next Minor release» и «delayed patches, which become available 12 months after their commercial release». [S31](https://doc.qt.io/qt-6.12/qt-releases.html): «Qt 6.11 \| Qt 6.11.3 \| 2027-03-17» в колонке «Standard support until». [Wiki Qt 6.11](https://wiki.qt.io/Qt_6.11_Release): 6.11.3 вышла 26.10.2026, уже после 6.12.0. Будут ли открытые 6.11.x дальше, не сказано. Проверено 11.12.2026 | Написать: «6.11 — последний выпуск 6.11.3 (26.10.2026); коммерческая поддержка до 17.03.2027 [S31]; для открытой версии исправления только до 6.12, дальше — отложенные патчи [S32]». Пересмотреть К9 у B, C, L: при К9 = 2 B = 75,4, финалисты не меняются. Учесть в «Открытых вопросах», п. 1 | Принять, как в колонке «Ожидалось». |
| R-2.1-3 | незначительное | `ADR-0001.md:173`, `:170` | «Чтобы A обошёл F, у F должны упасть К4, К5 и К7 на 1 каждый (79,8 против 78,6)». Арифметика неверна. Минус 1 по К4, К5 и К7 даёт F = 78,2, а 79,8 — это минус только по К4 и К5. При 79,8 > 78,6 A бы не обошёл F. Слова «проверено пересчётом» тоже не подтверждаются: в `.scratch/2.1/score.py` сценариев нет | `recalc.py`: 84,2 − (12 + 10 + 8)/5 = 78,2. Остальные числа раздела сошлись: отрывы 5,6 / 3,4 / 8,0 и 1,8 / 1,2 / 1,0; A с К7 = 4 — 80,2; B с К9 = 4 — 78,2 | Исправить на 78,2 и добавить сценарии в `score.py`. Раздел всё равно переписать по R-2.1-1 | Принять, как в колонке «Ожидалось». |
| R-2.1-4 | незначительное | `ADR-0001.md:238`, также `:137`, `:213` | «Кроме Qt Charts, под GPLv3 только Qt Graphs и Qt for WebAssembly». Список неполон. Кроме того, Qt Charts устарел с 6.10 | [S33 licensing 6.12](https://doc.qt.io/qt-6.12/licensing.html): только под GPLv3 также Qt Quick 3D, Qt Virtual Keyboard, Qt Network Authorization, Qt Qml Compiler, Qt HTTP Server, Qt GRPC, Qt MQTT, Qt CoAP, Qt Lottie Animation, Qt Quick Timeline, Qt Wayland Compositor, Qt Canvas Painter, Qt Quick 3D Physics. [Qt Charts 6.12](https://doc.qt.io/qt-6.12/qtcharts-index.html): «deprecated since Qt 6.10». Проверено 11.12.2026 | Убрать «только» и дать ссылку на полный список. Для Widgets-варианта важны Virtual Keyboard и Network Authorization: не брать | Принять, как в колонке «Ожидалось». |
| R-2.1-5 | незначительное | `ADR-0001.md:89`, `:186`, `:244`, `:257` | У [S4] указано: «порт musl» и «гарантий точности в ULP нет». Ни README крейта, ни docs.rs этого не говорят | [README libm](https://github.com/rust-lang/compiler-builtins/tree/main/libm): «A Rust implementations of the C math library», MIT. [docs.rs/libm](https://docs.rs/libm/latest/libm/): «libm in pure Rust». Ни musl, ни ULP там нет. Проверено 11.12.2026 | Написать: «точность в ULP не заявлена [S4]». Происхождение от musl дать с источником или убрать. Вывод «замерить в 2.3, п. 3» верен | Принять, как в колонке «Ожидалось». |
| R-2.1-6 | незначительное | `ADR-0001.md:29`, `:115`, `:239` | Команды `icacls` и размер Fixed Version приписаны [S12] и [S11]. В S12 их нет, они есть в S13. Размер: Tauri пишет «около 180 МБ» (прирост установщика), Microsoft — «over 250 MB» | [S13 distribution](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution): «The Fixed Version binaries are over 250 MB»; шаг 6 — `icacls` на Windows 10 с Fixed Version 120. [S12](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/evergreen-vs-fixed-version) этого не содержит. Проверено 11.12.2026 | Ссылки поменять на [S13]. Размер подписать: «≈180 МБ в установщике [S11], более 250 МБ на диске [S13]» | Принять, как в колонке «Ожидалось». |
| R-2.1-7 | незначительное | `ADR-0001.md:274` (S21) | Ссылка S21 на electron-builder отвечает 404. `check_links.py` проверяет только ссылки внутри репозитория, поэтому её не поймал | `https://www.electron.build/app-builder-lib.interface.portableoptions` — HTTP 404 (11.12.2026). Действующая страница: [PortableOptions](https://www.electron.build/docs/api/electron-builder.interface.portableoptions/) | Заменить ссылку | Принять, как в колонке «Ожидалось». |
| R-2.1-8 | незначительное | `ADR-0001.md:247` | «Папки `oracle/` с mpmath-оракулом в репозитории пока нет». В рабочей копии она есть: 37 файлов, незакоммичено, `git status` — `?? oracle/`, файлы от 11.12 00:16–00:38. Это идёт 1.5 | `ls oracle/`: `cli.py`, `freq.py`, `routh.py`, `tests/` и др. | Написать: «в коммитах нет, в рабочей копии идёт 1.5» — или убрать замечание | Принять, как в колонке «Ожидалось». |
| R-2.1-9 | незначительное | `ADR-0001.md:32` против `:33`, `:38`, `:41` | О1 применено неровно. D выбывает по политике производителя. E, J, M1 проходят, хотя у них нет никакой таблицы ОС, а это «можно собрать», а не «официально поддерживается» (ловушка из задания). Для D есть источник сильнее политики: список ОС, на которых Slint тестируют. По той же политике Slint вне поддержки и Windows 10 22H2 | [Slint macOS](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/macos/general/): «We test Slint on these macOS versions» — macOS 15 и 26, aarch64; это документация следующей версии. [S22](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/general/): «We aim to support every operating system version that its vendor still supports». Проверено 11.12.2026 | Для D сослаться на список тестируемых ОС. Для E, J, M1 явно написать «официального списка ОС нет» и объяснить, почему это «усл.», а не «нет». Итог отсева от этого не меняется | Принять, как в колонке «Ожидалось». |
| R-2.1-10 | предложение | `ADR-0001.md:34`, `:122` | У F в О1 стоит «да», К9 = 4. Но сроки macOS у Electron держатся на Chromium, а Chromium снимает старые macOS: Chrome 151 уже требует macOS 13. Поддерживаемых версий Electron три, выпуск каждые 8 недель — около полугода, как у Qt Community (К9 = 3). Мерки для F и B разные | [S18](https://github.com/electron/electron/blob/main/README.md): «macOS (Ventura and up)». [S19](https://www.electronjs.org/docs/latest/tutorial/electron-timelines): «8 weeks», «The latest three stable major versions are supported». Chrome 151 и macOS 13 — только вторичные: [MacRumors, 12.01.2026](https://www.macrumors.com/2026/01/12/google-chrome-150-last-version-support-macos-12/) | Добавить риск «Chromium снимет macOS 13 примерно через 1–2 года» и оценивать К9 одной меркой. При F К9 = 3 итог 82,8 | Принять, как в колонке «Ожидалось». |
| R-2.1-11 | предложение | `ADR-0001.md:34`, `:202–203` | Две детали переносных сборок для 2.4. (1) Цель `portable` у electron-builder при каждом запуске распаковывает приложение во временную папку. Это бьёт по холодному старту ≤ 3 с (NFR-PRF-003); папка zip от этого свободна. (2) WebView2 Fixed Version нельзя запускать с сетевого диска или UNC-пути. На ПК кафедры это вероятный сценарий | [PortableOptions](https://www.electron.build/docs/api/electron-builder.interface.portableoptions/), `unpackDirName` — распаковка в TEMP. [S13](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution), «Known issues for Fixed Version»: «Fixed Version cannot be run from a network location or UNC path». Проверено 11.12.2026 | В 2.4, п. 6 мерить старт у zip и у `portable` отдельно. В п. 7 проверить запуск A с сетевого диска. Добавить вопрос о сетевых дисках в В-1 | Принять, как в колонке «Ожидалось». |

## Что проверено и в порядке
**Факты по первоисточникам** (все — 11.12.2026). Проверено 50 фактов: 43 подтвердились, 2 — частично, 5 не подтвердились (R-2.1-1, -2, -4, -5, -8).

Особо запрошенные:
- **S55 (.NET 10).** В списке Windows нет обычной 10 22H2. Есть только «10 21H2 (E), 10 21H2 (IoT), 10 1809 (E), 10 1607 (E)», macOS — «27, 26, 15». Там же: «OS versions that are out of support by the OS publisher are not tested or supported by .NET». H выбывает по О1 верно.
- **S29 (Qt 6.12).** «macOS 14.4 or higher», «Qt 6.12 will be the last version to support Windows 10», Ubuntu 22.04 и 24.04 есть.
- **S30 (Qt 6.11).** «macOS 13 or higher», Windows 10 1809+, Ubuntu 22.04 и 24.04.
- **S31.** 6.11 — до 2027-03-17, 6.12 — до 2031-09-30, 6.12.0 вышла 30.09.2026. На страницах qt-releases и wiki 6.12 прямо не названа LTS. Вывод о LTS следует из пятилетнего срока: верен, но это вывод.
- **S22, S78.** Политика Slint подтвердилась дословно. У Apple последний выпуск — «macOS Ventura 13.7.8» 20.08.2025 и «macOS Sonoma 14.8.9» 06.08.2026.

**WebView2 на Windows 10:**
- S12, S13: Evergreen есть на всех Windows 11 и на «eligible» Windows 10. Microsoft пишет: «A small number of Windows 10 devices don't have the WebView2 Runtime installed».
- S13: установка без прав администратора идёт для текущего пользователя.
- S14: «until at least October 2028».
- S11: NSIS по умолчанию ставит для текущего пользователя, «does not require Administrator privileges»; `fixedVersion` — около 180 МБ; про переносную сборку ничего нет.
- Tauri в prerequisites пишет, что WebView2 есть на Windows 10 начиная с 1803. Это мягче, чем у Microsoft. Черновик верно опирается на Microsoft.

**О5 (FMA и fast-math):**
- **Rust.** S2: «exactly match IEEE 754-2008 (with roundTiesToEven»; FMA прямо не назван, следует из требования. S3: «Unspecified precision» у `sin`, `exp`, `powf`.
- **Clang.** «`on`» по умолчанию для C/C++. `-ffp-model=precise` оставляет `-ffp-contract=on`.
- **GCC.** «off for C in a standards compliant mode…, fast otherwise», то есть для C++ — `fast`.
- **MSVC.** `/fp:precise` с VS 2022 не делает слияний.
- **JVM.** JEP 306 отдаёт 403, поэтому проверено по JLS SE 25, §15.4: «always requires strict evaluation»; замена `a*b+c` на fma «not allowed unless the result can be proven to be identical». S62 `StrictMath`: fdlibm 5.3.
- **Julia.** `muladd` «may be implemented as an fma»; ядро `sin`/`cos` (`sincos16_kernel_hilo`) использует `muladd`. Оценка «усл.» верна.
- **Dart.** Первоисточника о слиянии FMA в Dart VM/AOT не нашёл. Черновик и не опирается на Dart: у G ядро на Rust.

**Ещё 30 источников** — подтвердились:
- **Rust, Tauri, AppImage:** S1 (Tier 1, Windows 10+, glibc 2.17+, macOS 11+; wasm32 — Tier 2); S10 (Tauri: Windows 7+, macOS 10.15+); S16 (libfuse2, libfuse2t64; есть `--appimage-extract-and-run`); S17 (#4917 открыт).
- **Electron:** S18 (Windows 10+, Ventura+, MIT); S19.
- **Slint, egui:** S23 (AboutSlint **или** значок); S24 (закрыт «not planned», есть пример plotter); S25 (AccessKit только Windows и macOS).
- **Qt и C++:** S33 и S47 (Qt Charts и Qt for WebAssembly — GPLv3; «Printing is not supported» в WASM); S37 (Qwt — LGPL 2.1 с исключениями); S39 (у cxx-qt нет привязок Rust к QWidgets, MIT/Apache-2.0); S44 (Boost `cpp_double_fp_backend`; версию 1.89 страница не называет).
- **Flutter:** S49 (Windows 10 и 11, macOS 12–27, Ubuntu 20.04–24.04); S50 (три DLL VC++ рядом с exe, zip).
- **Avalonia:** S57 (Windows 10 22H2 — Tier 2, macOS 13 — Tier 3).
- **Kotlin:** S59 (Compose 1.13.0: macOS 13 arm64, Windows 10, Ubuntu 20.04; Desktop — Stable, Web — Beta); S60 (Linux «Not supported», JAB «disabled by default»).
- **Julia:** S65 (Tier 1; WASM нет).
- **Python:** S70 (PySide6 6.11.0: `macosx_13_0`, `manylinux_2_34`, LGPL-3.0).
- **Pascal, Delphi:** S73 (FPC 3.2.2 — Win64, Linux x86_64, macOS aarch64); S77 (по выдаче поиска, docwiki — 403, как и пометил автор).
- **S79:** Python 57,9; TypeScript 43,6; C++ 23,5; Rust 14,8; Kotlin 10,8; Dart 5,9; Delphi 2,5 %; Julia — 0 %.

**Оценки К1–К14:**
- У каждой оценки есть словесное обоснование. Кроме R-2.1-1 и R-2.1-2, противоречий с источниками не найдено.
- Пересчёт тремя наборами весов совпал с таблицей черновика до десятой у всех 12 вариантов. Суммы весов — 100.

**Р-2:**
- Черновик не подменяет решение пользователя. В статусе и в разделе «Решение» стоит «не принято».
- Финалисты взяты по утверждённому методу (Р-9). Добавить B в 2.4 и перестроить 2.4 («один интерфейс в двух оболочках») вынесено в открытые вопросы как решение пользователя.
- Отход от ожидания в DECISIONS («ожидаю A») показан явно: лидер F.

**Ссылки:** `check_links.py` — «Проверено файлов: 198, битых ссылок: 0».

## Что не проверялось
- Остальные около 35 источников: S5–S9, S15, S26–S28, S34–S36, S38, S43, S45, S46, S48, S51–S54, S56, S61, S63, S64, S67–S69, S71, S72, S74–S76. Выборка — больше 10, как требовало задание.
- Отдельно не проверены: «Clang — `on` с версии 14» (заметки к Clang 14); PySide6 6.12 и macOS 14.0; дата выхода FPC 3.2.2 (на странице загрузки её нет).
- Внешние ссылки целиком на «живость» не проверялись. Найден один ответ 404 (S21).
- JEP 306 и docwiki Embarcadero отдают 403. Ограничение не обходилось. Для JEP 306 взят JLS, Delphi оставлен по выдаче поиска.
- Размеры сборок, время запуска, Gatekeeper — это замеры 2.4, здесь не проверялись.
