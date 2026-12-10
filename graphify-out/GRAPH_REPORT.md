# Graph Report - TAY-4  (2026-12-11)

## Corpus Check
- 113 files · ~385,507 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 5 file(s) not represented in the graph (top: (none) 5)

## Summary
- 1786 nodes · 3466 edges · 129 communities (99 shown, 30 thin omitted)
- Extraction: 90% EXTRACTED · 10% INFERRED · 0% AMBIGUOUS · INFERRED: 334 edges (avg confidence: 0.83)
- Token cost: 3,389,569 input · 0 output

## Community Hubs (Navigation)
- Ревью сборки B и Рауса D
- Ревью осей H и вывода I
- Анализ K2: корни и замкнутая система
- NFR и эталонные случаи скорости
- Оси, процесс и минимум (H/F/G)
- Корни C и их ревью
- Сценарии UC и ГЛ
- Ревью главного окна J
- Вывод чисел и таблиц (I)
- FR диаграмм GRF
- Схема главного окна (J)
- Регресс по аудиту оригинала
- Ревью ввода K и решение О-12
- Сборка B: звенья и Delphi
- FR окна «Анализ»
- tracker.py: команды
- FR Рауса и Гурвица
- Ревью ввода K, ранние раунды
- tracker.py: даты и служебное
- Корни C: методы
- Минимум G: интегралы и tрег
- FR процесса: запаздывание
- Подэтап 1.2 и ВН-01
- Глоссарий и оракул mpmath
- ROADMAP и развилки
- «Выбор области» и FR процесса
- FR командной строки CLI
- Режим совместимости и причуды
- tracker.py: решения
- FR вывода OUT
- Ревью K2, раунд 3
- CHANGELOG и замечания
- Ввод и файлы .vrt (K)
- Ревью этапа 0.4
- Ревью вывода I, О-5
- FR оболочки UI
- Double-double и точная сборка
- Многочлены B/C
- Ревью FR 1.1
- Ревью минимума G, раунд 3
- Процесс и правила работы
- Политика допусков
- Сравнение стеков 2.1
- K2: совместимость
- FR корней ROO
- FR: режим совместимости
- Ревью процесса F и MSG-011
- Ревью K2, раунд 1
- FR анализа: обзор
- FR отметок частот
- FR вывода и оболочки: обзор
- Ревью сборки B, раунды 1–2
- Частотные E: граничные случаи
- Риски и квадратура N(a)
- tracker.py: пункты графика
- Паде: точность фазы
- FR входа в минимум
- Ревью минимума G, раунды 1–2
- Скрипты check_links и parity
- Паде и эталон golden
- Раус D: таблица и Штурм
- FR файлов FIL
- FR минимума: О-13
- FR окон ввода INP
- FR звеньев SCH
- Учёт: tracker README
- Ревью FR-2 и Р-1
- tracker.py: график
- Процесс F: DOPRI5 и история
- Ворота этапа 0
- Ревью частотных E, раунд 1
- Ревью процесса F, раунд 1
- tracker.py: синхронизация Excel
- FR нелинейности и ГЛ
- FR ошибок построения
- Характеристический многочлен и Паде
- Ревью этапа 0.5
- Ревью частотных E, раунд 3
- Ревью процесса F, раунд 2
- Задание 1.1
- FR выбора звена
- Ревью этапа 0.2
- Delphi заморожена
- Р-1 и эталон mpmath
- K2: фазовый портрет
- Оси Delphi Coords
- Числа совместимости UC
- FR структуры процесса
- Решение О-4: семейство кривых
- FR варианта при запуске
- Решение Р-2: стек
- Мини-CI на трёх ОС
- Ревью FR-1
- Узлы сеток (О-16)
- Раус: итог R+ R0
- Процесс: начальные условия
- Решение О-5: косые черты
- Процесс: воздействия
- K2: ползунок, знаки
- Каталог сообщений MSG
- Шаблоны задания и требования
- tracker.py: исключения
- FR типа 2, ПИД
- М-K-005 Порядок до 60
- FR-INP-001 Режимы «Формирование элементо
- Q-001 Сетка значений накоплением
- Q-004 Таблица частот: узел сетки вместо 
- Q-011 Живая кривая сдвинута на 1 пиксель
- Q-025 Закрытие заставки не кнопкой «OK»
- NFR-PLT-002: Работа без интернета
- NFR-SEC-001: Безопасная работа с файлами
- adr.md
- external-request.md
- Ветки: main, feat/, fix/, docs/
- Правила кода (линтер, ссылка на мат. спе
- Conventional Commits
- Запрещённые материалы оригинала (exe, HL
- Правила тестов (покрытие ядра ≥90 %, мут
- М-K-093 Время нарастания tн 10→90 %
- М-K-097 Недопустимые кривые и сообщения 
- FR-INP-025 Команды ввода недоступны во в
- Q-005 Таблица частот: корни и множитель 
- Q-009 Шаг оси кратен 0,01
- Q-010 Подписи делений осей («-0.00»)
- Q-015 Размер рисунка при печати по экран
- Q-016 «Отмена» в диалоге принтера
- Q-020 «Выбор области»: границы отмены
- Q-024 Сброс размера окна при показе
- Q-031 Побочное уменьшение порядка систем

## God Nodes (most connected - your core abstractions)
1. `k2_analysis.md — меню «Анализ» и показатели качества (блок K)` - 64 edges
2. `g_minimum.md: поиск минимума I₁, I₂, tрег (блок G)` - 47 edges
3. `h_graph.md: оси диаграмм, сетка, курсор, масштаб (блок H)` - 40 edges
4. `Переходный процесс (спецификация F)` - 39 edges
5. `i_output.md — вывод чисел, таблицы результатов, файл Control.tab (блок I)` - 37 edges
6. `Область GRF — окна диаграмм` - 36 edges
7. `k_input_vrt.md — поля ввода и файл .vrt` - 35 edges
8. `Спецификация B: сборка системы, звенья, W(p), замыкание, Паде` - 34 edges
9. `Регресс по ошибкам оригинала (TC-AUD)` - 33 edges
10. `Устойчивость: Раус, Гурвиц, сетка A×B (спецификация D)` - 31 edges

## Surprising Connections (you probably didn't know these)
- `Публикация репозитория на GitHub (FlosVacui/TAY-4)` --conceptually_related_to--> `Материалы оригинала ТАУ-3 не кладём в репозиторий`  [INFERRED]
  docs/history/JOURNAL.md → CLAUDE.md
- `CONTRIBUTING.md (правила разработки)` --references--> `Как ведётся разработка ТАУ-4`  [EXTRACTED]
  CONTRIBUTING.md → docs/PROCESS.md
- `CHANGELOG ТАУ-4` --references--> `1.1 Требования FR и «Паритет»`  [EXTRACTED]
  CHANGELOG.md → docs/ROADMAP.md
- `CHANGELOG ТАУ-4` --references--> `1.2 Математические спецификации`  [EXTRACTED]
  CHANGELOG.md → docs/ROADMAP.md
- `Приёмка подэтапа (DoD)` --references--> `CHANGELOG ТАУ-4`  [EXTRACTED]
  docs/PROCESS.md → CHANGELOG.md

## Import Cycles
- None detected.

## Hyperedges (group relationships)
- **Защита публичного репозитория от материалов оригинала** — contributing_forbidden_materials [INFERRED 0.85]
- **Tracker lossless sync mechanism** — docs_reviews_rv_0_5_2_merge3, docs_reviews_rv_0_5_1_r_0_5_1, docs_reviews_rv_0_5_1_r_0_5_2 [INFERRED 0.85]
- **Project document templates** — docs_templates_adr_adr_template, docs_templates_brief_brief_template, docs_templates_external_request_external_request, docs_templates_journal_entry_journal_entry, docs_templates_review_report_review_report_template, docs_templates_test_case_test_case_template [INFERRED 0.75]
- **Documentation review process** — docs_reviews_rv_0_4_1_review_levels, docs_templates_review_report_proof_rule, docs_templates_review_report_review_report_template, docs_templates_review_report_finding_numbering [INFERRED 0.85]
- **Цикл подэтапа: DoR → исполнение → ревью → доработка → DoD → ворота** — claude_substage_full_cycle, docs_process_dor, docs_process_rework, docs_process_dod, docs_process_stage_gates, docs_process_review_levels [EXTRACTED 1.00]
- **Иерархия эталонов и допусков: mpmath, Delphi, golden.txt, политика допусков** — docs_roadmap_reference_precedence, docs_roadmap_substage_1_3, docs_roadmap_substage_1_4, docs_roadmap_substage_1_5, docs_roadmap_golden_txt, docs_briefs_1_3_tolerances_md [EXTRACTED 1.00]
- **Выбор стека: веса Р-9 → критерии → варианты A–M → ADR-0001 → Р-2, Р-3, Р-6** — docs_decisions_r_9, docs_briefs_2_1_stack_criteria, docs_roadmap_stack_variants, docs_briefs_2_1_adr_0001, docs_decisions_r_2, docs_decisions_r_3, docs_decisions_r_6 [INFERRED 0.85]
- **Основной режим: три стадии Аберта–Эрлиха с оценками и метками** — docs_math_c_roots_m_c_010, docs_math_c_roots_m_c_011, docs_math_c_roots_m_c_012, docs_math_c_roots_m_c_013, docs_math_c_roots_m_c_014, docs_math_c_roots_m_c_015, docs_math_c_roots_m_c_016, docs_math_c_roots_m_c_017, docs_math_c_roots_m_c_018, docs_math_c_roots_m_c_019 [EXTRACTED 1.00]
- **Замыкание системы: P₀, P_G, P_H, P_f → D, Φ, W_h, W_x** — docs_math_b_scheme_m_b_035, docs_math_b_scheme_m_b_036, docs_math_b_scheme_m_b_037, docs_math_b_scheme_m_b_038, docs_math_b_scheme_m_b_039, docs_math_b_scheme_m_b_041 [EXTRACTED 1.00]
- **Применения относительного правила нуля ε₀ (М-B-003)** — docs_math_b_scheme_m_b_003, docs_math_b_scheme_m_b_011, docs_math_b_scheme_m_b_015, docs_math_b_scheme_m_b_051, docs_math_b_scheme_m_b_060, docs_math_b_scheme_m_b_061, docs_math_c_roots_m_c_002 [EXTRACTED 1.00]
- **Конвейер критерия Рауса: нули → масштаб → таблица → особые строки → точный пересчёт → итог** — docs_math_d_routh_m_d_003, docs_math_d_routh_m_d_004, docs_math_d_routh_m_d_005, docs_math_d_routh_m_d_006, docs_math_d_routh_m_d_007, docs_math_d_routh_m_d_008, docs_math_d_routh_m_d_009 [EXTRACTED 1.00]
- **Точное рациональное число интервалов сетки, половина к чётному, одно округление узлов** — docs_math_d_routh_m_d_001, docs_math_d_routh_m_d_002, docs_math_e_freq_m_e_008, docs_math_f_process_m_f_002 [INFERRED 0.95]
- **Интегрирование DOPRI5 с плотным выводом, поверхностями и локализацией событий** — docs_math_f_process_m_f_013, docs_math_f_process_m_f_014, docs_math_f_process_m_f_015, docs_math_f_process_m_f_016, docs_math_f_process_m_f_017, docs_math_f_process_m_f_010 [EXTRACTED 1.00]
- **Конвейер поиска минимума: сетка → критерии → tрег → горизонт → процесс → интегралы → лучший → пропуск → таблица** — docs_math_g_minimum_m_g_001, docs_math_g_minimum_m_g_002, docs_math_g_minimum_m_g_003, docs_math_g_minimum_m_g_004, docs_math_g_minimum_m_g_005, docs_math_g_minimum_m_g_006, docs_math_g_minimum_m_g_007, docs_math_g_minimum_m_g_008, docs_math_g_minimum_m_g_009, docs_math_g_minimum_m_g_011 [EXTRACTED 1.00]
- **Команды масштаба через Apply: «Выбор области», зум, рамка, сдвиг, флаги пересчёта** — docs_math_h_graph_m_h_011, docs_math_h_graph_m_h_012, docs_math_h_graph_m_h_013, docs_math_h_graph_m_h_021 [EXTRACTED 1.00]
- **Логарифмическая ось ЛАЧХ: сетка, сплайн LahT, сдвиги и строка курсора** — docs_math_h_graph_m_h_008, docs_math_h_graph_m_h_016, docs_math_h_graph_m_h_020, docs_math_h_graph_m_h_009 [INFERRED 0.85]
- **Правила «значение → строка» (§4.1): запись, округление, ноль, порядок, подпись, ширина** — docs_math_i_output_m_i_013, docs_math_i_output_m_i_003, docs_math_i_output_m_i_002, docs_math_i_output_m_i_004, docs_math_i_output_m_i_001, docs_math_i_output_m_i_011, docs_math_i_output_m_i_014 [EXTRACTED 1.00]
- **Порядок записи таблицы: клетки → чистка кодов → перекодировка → блок → файл или печать** — docs_math_i_output_m_i_014, docs_math_i_output_m_i_006, docs_math_i_output_m_i_007, docs_math_i_output_m_i_008, docs_math_i_output_m_i_009, docs_math_i_output_m_i_010 [EXTRACTED 1.00]
- **Порядок первой отрисовки схемы в растр: размеры, заголовок, линии, буквы, стрелки, кружки, метки** — docs_math_j_main_m_j_002, docs_math_j_main_m_j_008, docs_math_j_main_m_j_004, docs_math_j_main_m_j_005, docs_math_j_main_m_j_006, docs_math_j_main_m_j_007, docs_math_j_main_m_j_011, docs_math_j_main_m_j_003 [EXTRACTED 1.00]
- **Частотные показатели по глобальному поиску: A0, M, ωр, ωп, ωc/γ, ω180/Gm** — docs_math_k2_analysis_m_k_071, docs_math_k2_analysis_m_k_100, docs_math_k2_analysis_m_k_101, docs_math_k2_analysis_m_k_102, docs_math_k2_analysis_m_k_103, docs_math_k2_analysis_m_k_104, docs_math_k2_analysis_m_k_105 [EXTRACTED 1.00]
- **Показатели переходного процесса: y∞, σ, tм, tн, tр, установление, число колебаний** — docs_math_k2_analysis_m_k_090, docs_math_k2_analysis_m_k_091, docs_math_k2_analysis_m_k_092, docs_math_k2_analysis_m_k_093, docs_math_k2_analysis_m_k_094, docs_math_k2_analysis_m_k_095, docs_math_k2_analysis_m_k_096 [EXTRACTED 1.00]
- **Чтение и запись файла варианта: .vrt, JSON, отбор, причины отказа** — docs_math_k_input_vrt_m_v_008, docs_math_k_input_vrt_m_v_009, docs_math_k_input_vrt_m_v_010, docs_math_k_input_vrt_m_v_011, docs_math_k_input_vrt_m_v_012 [EXTRACTED 1.00]
- **Сверка точности: допуски, mpmath, эталоны oracle, Раус** — docs_requirements_srs_nfr_acc_001, docs_requirements_srs_nfr_acc_003, docs_requirements_srs_mpmath_reference, docs_requirements_srs_oracle_branch, docs_testing_tolerances, docs_math_d_routh [EXTRACTED 1.00]
- **Бюджеты скорости: эталонная машина и эталонные случаи** — docs_requirements_srs_nfr_prf_001, docs_requirements_srs_reference_machine, docs_requirements_srs_min_department_pc, docs_requirements_srs_es_1, docs_requirements_srs_es_2, docs_requirements_srs_es_3 [EXTRACTED 1.00]
- **Решения пользователя 03.11.2026 в NFR** — docs_requirements_srs_v_2, docs_requirements_srs_v_3, docs_decisions_r_9, docs_requirements_srs_nfr_plt_001, docs_requirements_srs_nfr_use_001 [EXTRACTED 1.00]
- **Единое правило сетки буквенных параметров (точное частное, узел от + k·шаг, О-16)** — docs_requirements_fr_analysis_exact_grid_quotient, docs_requirements_fr_analysis_fr_rth_002, docs_requirements_fr_analysis_fr_roo_002, docs_requirements_fr_analysis_fr_min_003, docs_requirements_fr_analysis_fr_anl_008, docs_requirements_fr_analysis_fr_qlt_006 [EXTRACTED 1.00]
- **Методы режима совместимости 1.1 (Бэрстоу, Паде 2/4, РК4, буфер 1024)** — docs_requirements_fr_analysis_compat_mode_1_1, docs_requirements_fr_analysis_fr_rth_003, docs_requirements_fr_analysis_fr_roo_005, docs_requirements_fr_analysis_fr_frq_005, docs_requirements_fr_analysis_fr_prc_006, docs_requirements_fr_analysis_fr_prc_007 [EXTRACTED 1.00]
- **Частотные показатели с глобальным поиском и развёрнутой фазой** — docs_requirements_fr_analysis_fr_qlt_003, docs_requirements_fr_analysis_fr_qlt_004, docs_requirements_fr_analysis_fr_anl_004, docs_requirements_fr_analysis_fr_anl_010, docs_requirements_fr_analysis_fr_anl_011, docs_requirements_fr_analysis_global_maximum_search [INFERRED 0.85]
- **Клавиши F1–F10: справка, ширма, снимки, рисунок, выход** — docs_requirements_fr_output_shell_fr_ui_011, docs_requirements_fr_output_shell_fr_hlp_001, docs_requirements_fr_output_shell_fr_hlp_002, docs_requirements_fr_output_shell_fr_hlp_003, docs_requirements_fr_output_shell_fr_out_013, docs_requirements_fr_output_shell_fr_out_011, docs_requirements_fr_output_shell_fr_out_010, docs_requirements_fr_output_shell_fr_ui_010 [EXTRACTED 1.00]
- **Вывод таблиц в Control.tab и на принтер** — docs_requirements_fr_output_shell_fr_out_001, docs_requirements_fr_output_shell_fr_out_002, docs_requirements_fr_output_shell_fr_out_003, docs_requirements_fr_output_shell_fr_out_004, docs_requirements_fr_output_shell_fr_out_005, docs_requirements_fr_output_shell_fr_out_006, docs_requirements_fr_output_shell_fr_out_007, docs_requirements_fr_output_shell_fr_out_016 [EXTRACTED 1.00]
- **Файлы результатов командной строки (/bode, /nyquist, /ach, /step, /roots, /quality, /tf)** — docs_requirements_fr_output_shell_fr_cli_007, docs_requirements_fr_output_shell_fr_cli_008, docs_requirements_fr_output_shell_fr_cli_009, docs_requirements_fr_output_shell_fr_cli_010, docs_requirements_fr_output_shell_fr_cli_011, docs_requirements_fr_output_shell_fr_cli_012, docs_requirements_fr_output_shell_fr_cli_013, docs_requirements_fr_output_shell_fr_cli_017 [EXTRACTED 1.00]
- **Причуды, рекомендованные к повтору в режиме совместимости (вариант С, до решения Р-1)** — docs_requirements_quirks_q_003, docs_requirements_quirks_q_004, docs_requirements_quirks_q_005, docs_requirements_quirks_q_007, docs_requirements_quirks_q_009, docs_requirements_quirks_compatibility_mode [EXTRACTED 1.00]
- **Критерии К1–К14 рекомендуемого набора весов** — docs_requirements_stack_criteria_k1, docs_requirements_stack_criteria_k2, docs_requirements_stack_criteria_k3, docs_requirements_stack_criteria_k4, docs_requirements_stack_criteria_k5, docs_requirements_stack_criteria_k6, docs_requirements_stack_criteria_k7, docs_requirements_stack_criteria_k8, docs_requirements_stack_criteria_k9, docs_requirements_stack_criteria_k10, docs_requirements_stack_criteria_k11, docs_requirements_stack_criteria_k12, docs_requirements_stack_criteria_k13, docs_requirements_stack_criteria_k14, docs_requirements_stack_criteria_weights_recommended [EXTRACTED 1.00]
- **Ползунок параметра CONTROL 2** — docs_requirements_fr_scheme_input_fr_inp_022, docs_requirements_fr_scheme_input_fr_inp_023, docs_requirements_fr_scheme_input_fr_inp_024, docs_requirements_fr_scheme_input_fr_inp_028, docs_requirements_fr_scheme_input_ov_a_16 [EXTRACTED 1.00]
- **Цикл ревью подэтапа 1.1: качество, полнота, проверка доработки** — docs_reviews_rv_1_1_1a, docs_reviews_rv_1_1_1b, docs_reviews_rv_1_1_2 [EXTRACTED 1.00]
- **Замечания к арифметике double-double в сборке системы** — docs_reviews_rv_1_2_b_1_double_double, docs_reviews_rv_1_2_b_1_r_1_2_2, docs_reviews_rv_1_2_b_1_r_1_2_4, docs_reviews_rv_1_2_b_1_r_1_2_11, docs_reviews_rv_1_2_b_2_r_1_2_152, docs_reviews_rv_1_2_b_2_r_1_2_158 [INFERRED 0.85]
- **UC-03…06 на одной схеме T₁ = 1,17; T₂ = 0,73; T₃ = 0,37** — docs_requirements_use_cases_uc_03, docs_requirements_use_cases_uc_04, docs_requirements_use_cases_uc_05, docs_requirements_use_cases_uc_06 [EXTRACTED 1.00]
- **Раунды ревью сборки системы b_scheme (3–5)** — docs_reviews_rv_1_2_b_3, docs_reviews_rv_1_2_b_4, docs_reviews_rv_1_2_b_5 [EXTRACTED 1.00]
- **Раунды ревью корней c_roots (1–4)** — docs_reviews_rv_1_2_c_1, docs_reviews_rv_1_2_c_2, docs_reviews_rv_1_2_c_3, docs_reviews_rv_1_2_c_4 [EXTRACTED 1.00]
- **Раунды ревью Рауса d_routh (1–4)** — docs_reviews_rv_1_2_d_1, docs_reviews_rv_1_2_d_2, docs_reviews_rv_1_2_d_3, docs_reviews_rv_1_2_d_4 [EXTRACTED 1.00]
- **Цепочка замечаний, сведённых к единому правилу сетки** — docs_reviews_rv_1_2_e_1_unified_grid_rule, docs_reviews_rv_1_2_e_1_r_1_2_702, docs_reviews_rv_1_2_g_1_r_1_2_605, docs_reviews_rv_1_2_e_3_r_1_2_1401 [EXTRACTED 1.00]
- **Правила поиска среза и ω180 на панели запасов** — docs_reviews_rv_1_2_e_1_r_1_2_701, docs_reviews_rv_1_2_e_3_r_1_2_1402, docs_reviews_rv_1_2_e_3_r_1_2_1403, docs_reviews_rv_1_2_e_3_r_1_2_1404, docs_reviews_rv_1_2_e_3_r_1_2_1405 [INFERRED 0.85]
- **Вычисление интегральных оценок I₁ и I₂ по режимам** — docs_reviews_rv_1_2_g_1_r_1_2_601, docs_reviews_rv_1_2_f_1_r_1_2_801, docs_reviews_rv_1_2_f_1_r_1_2_802, docs_reviews_rv_1_2_f_1_r_1_2_803, docs_reviews_rv_1_2_g_1_r_1_2_607, docs_reviews_rv_1_2_g_2_r_1_2_620 [INFERRED 0.85]
- **Применение Р-1: ни одна причуда 1.1 не повторяется (граф, ноль, поле ввода)** — docs_reviews_rv_1_2_h_1_r1_no_quirks, docs_reviews_rv_1_2_h_1_r_1_2_401, docs_reviews_rv_1_2_h_1_r_1_2_402, docs_reviews_rv_1_2_i_1_r_1_2_202, docs_reviews_rv_1_2_i_2_r_1_2_219 [EXTRACTED 1.00]
- **Цепочка правок строк экспоненты Fmt (R-408 → R-1705/1706 → R-1731)** — docs_reviews_rv_1_2_h_3_fmt_ffgeneral, docs_reviews_rv_1_2_h_1_r_1_2_408, docs_reviews_rv_1_2_h_3_r_1_2_1705, docs_reviews_rv_1_2_h_3_r_1_2_1706, docs_reviews_rv_1_2_h_4_r_1_2_1731 [EXTRACTED 1.00]
- **Нули e как события DOPRI5 и оценка ошибки интегралов I₁/I₂** — docs_reviews_rv_1_2_g_3_dopri5_main_mode, docs_reviews_rv_1_2_g_3_r_1_2_1601, docs_reviews_rv_1_2_g_3_r_1_2_1602, docs_reviews_rv_1_2_g_4_r_1_2_1631, docs_reviews_rv_1_2_g_4_r_1_2_1632 [EXTRACTED 1.00]
- **NG label rule conflict between j_main and k_input_vrt (resolved by O-12)** — docs_reviews_rv_1_2_j_2_r_1_2_319, docs_reviews_rv_1_2_j_4_r_1_2_1921, docs_reviews_rv_1_2_k_4_r_1_2_2031, docs_briefs_1_2_o_12, docs_requirements_quirks_q_030 [EXTRACTED 1.00]
- **Delphi Extended/RTL arithmetic diverging from TAU-4 exact rule** — docs_reviews_rv_1_2_i_3_r_1_2_1804, docs_reviews_rv_1_2_j_3_r_1_2_1901, docs_reviews_rv_1_2_k_3_r_1_2_2009, docs_reviews_rv_1_2_j_3_x87_extended_arithmetic [INFERRED 0.85]
- **Table cell format consistency across i_output, g_minimum and c_roots** — docs_reviews_rv_1_2_i_3_r_1_2_1802, docs_reviews_rv_1_2_i_4_r_1_2_1831, docs_reviews_rv_1_2_i_4_r_1_2_1832, docs_briefs_1_2_o_13 [EXTRACTED 1.00]
- **Цепочка исправлений гармонической линеаризации и устойчивости автоколебаний** — docs_reviews_rv_1_2_k2_1_r_1_2_912, docs_reviews_rv_1_2_k2_2_r_1_2_942, docs_reviews_rv_1_2_k2_3_r_1_2_2101, docs_reviews_rv_1_2_k2_3_r_1_2_2102, docs_reviews_rv_1_2_k2_3_r_1_2_2104, docs_reviews_rv_1_2_k2_3_decision_o_9 [EXTRACTED 1.00]
- **Что получает режим совместимости 1.1 (методы и причуды)** — docs_reviews_rv_1_2_k2_1_compat_mode, docs_reviews_rv_1_2_k2_1_r_1_2_921, docs_reviews_rv_1_7_1_r_1_7_2, docs_reviews_rv_1_7_1_decision_r_1, docs_testing_cases_audit_regress_tc_aud_004 [INFERRED 0.75]
- **Кейсы TC-AUD на варианте fixtures/audit/a1-lach.json** — docs_testing_cases_audit_regress_tc_aud_002, docs_testing_cases_audit_regress_tc_aud_007, docs_testing_cases_audit_regress_tc_aud_013, docs_testing_cases_audit_regress_tc_aud_014, docs_testing_cases_audit_regress_tc_aud_017, docs_testing_cases_audit_regress_tc_aud_018, docs_testing_cases_audit_regress_tc_aud_023 [EXTRACTED 1.00]

## Communities (129 total, 30 thin omitted)

### Community 0 - "Ревью сборки B и Рауса D"
Cohesion: 0.05
Nodes (23): Спецификация B: сборка системы, звенья, W(p), замыкание, Паде, Частотные характеристики и таблица частот (спецификация E), М-K-030 Кривая Николса, М-K-031 Критические точки Николса, RV-1.2-b-3: ревью сборки системы B, раунд 3, Double-double арифметика М-B-040 (TwoProd, порог 2⁻⁹⁶⁹), FR-RTH-009: ошибка сборки системы в таблице Рауса, MSG-011: отказ при 1 + K = 0 или D ≡ 0 (ОМ-B-1) (+15 more)

### Community 1 - "Ревью осей H и вывода I"
Cohesion: 0.06
Nodes (56): Ревью RV-1.2-h-1 (h_graph.md, раунд 1), NiceAxis (Coords.pas) — подбор оси пяти клеток, R-1.2-401: совместимость повторяет Q-009/Q-010 вопреки Р-1, R-1.2-402: Q-020 — единая граница отмены для процесса и АЧХ, R-1.2-403: «Выбор области» (N1Click) и Apply — разные пути, R-1.2-404: формула |M| = 10^(L/20), R-1.2-405: LahT посчитан не тем сплайном (прогонка Coords.pas), R-1.2-406: геометрия окна — все 20 записей ×k (+48 more)

### Community 2 - "Анализ K2: корни и замкнутая система"
Cohesion: 0.06
Nodes (40): М-K-001 Снимок системы для анализа, М-K-002 Замкнутая система Φ и разомкнутый канал Wx, М-K-003 Точный предел в нуле (A0), М-K-004 Сетки и события частотных пунктов, М-K-010 Корни трёх многочленов (полюса, нули, замкнутая), М-K-011 Классификация корней по оценке погрешности r_i, М-K-012 Степень устойчивости η, М-K-023 Устойчивость при K = 1 и текст панели годографа (+32 more)

### Community 3 - "NFR и эталонные случаи скорости"
Cohesion: 0.06
Nodes (36): FR-MIN-010 (поиск минимума в фоне), FR-SCH-002 Структура связей и характеристический многочлен, Q-006 Остановка РК4 по пикселю, CONTROL 1.1 (Delphi, 80-битный Extended), ЭС-1: процесс 6-го порядка с Паде 4 и реле, ЭС-2: ЛАЧХ 10-го порядка, 1000 частот, ЭС-3: корневой годограф 10-го порядка, 10 000 точек, Каталог сообщений об ошибках (+28 more)

### Community 4 - "Оси, процесс и минимум (H/F/G)"
Cohesion: 0.12
Nodes (32): Переходный процесс (спецификация F), М-G-003: ошибка e = f − y, I₁, I₂, число критериев, предел tрег, М-G-010: подпись варианта и вид кривой e(t), Q-006: останов по пикселю в 1.1 (исправлен), h_graph.md: оси диаграмм, сетка, курсор, масштаб (блок H), Банковское округление (половина к чётному), Пять диаграмм: годограф, Найквист, ЛАЧХ/ЛФЧХ, АЧХ, процесс, М-H-001: NiceAxis — окно процесса, горизонт поиска, эталон сверки (+24 more)

### Community 5 - "Корни C и их ревью"
Cohesion: 0.12
Nodes (14): Спецификация C: корни многочлена и корневой годограф, RV-1.2-c-1: ревью корней C (DeepSeek), раунд 1, Метод Аберта–Эрлиха, основной режим корней (М-C-010…022), Бэрстоу–Ньютон, режим совместимости 1.1 (М-C-050…052), Круги включения М-C-017 и группы кратных корней М-C-018, ОМ-C-1: ложный квадратичный множитель Бэрстоу 1.1 (roots.pas), RV-1.2-c-2: ревью корней C (DeepSeek), раунд 2, Единое правило сетки: точное Round((x₁ − x₀)/h) в рациональной арифметике (+6 more)

### Community 6 - "Сценарии UC и ГЛ"
Cohesion: 0.10
Nodes (19): Сценарии использования (UC) по лабораторным и ДЗ, Покрытие UC → FR (99 FR из 264), Замечания к FR из сценариев (автоколебания, подбор по цели, список A), Метод гармонической линеаризации реле с зоной q(a), ОВ-UC-3 Параметры типа 2 для реле с зоной не проверены запуском, ОВ-UC-7 Какое звено заменяет интегратор в астатической схеме, ОВ-UC-9 Допуски σ, tр, M связать с tolerances.md (1.3), UC-01 Частотные характеристики звена второго порядка (ЛР-1) (+11 more)

### Community 7 - "Ревью главного окна J"
Cohesion: 0.09
Nodes (28): RV-1.2-j-1: review of j_main.md (round 1), check_geometry.py independent scheme geometry recomputation, R-1.2-301: summators and point u misplaced in K-J-1/K-J-2, R-1.2-302: G and H feedback directions swapped, circle h on line 25, R-1.2-304: false remark on FR-SCH-001 about z input, R-1.2-305: R/N startup question asked once (normal) vs always (portable), R-1.2-306: click ignored on ParErr>0 or computing, not 'dialog open', R-1.2-308: original artifacts (address, snapshot name, DFM) in public spec (+20 more)

### Community 8 - "Вывод чисел и таблиц (I)"
Cohesion: 0.14
Nodes (13): i_output.md — вывод чисел, таблицы результатов, файл Control.tab (блок I), AnsiToOem866 (UstPrn.pas:63), Признак code.dos (вывод таблиц в CP866), Файл Control.tab, Папка данных (FR-OUT-015), Delphi Str(V:W:D) / StrF (Common.pas:240), DoOutput (UstPrn.pas:77), Normalize / NormalizeNum (Common.pas:294, :321) (+5 more)

### Community 9 - "FR диаграмм GRF"
Cohesion: 0.12
Nodes (26): FR-FRQ-015: ЛАЧХ: размер клеток по оси дБ (снято: дубль FR-GRF-017), FR-FRQ-017: ЛАЧХ: значения в точке курсора (снято: дубль FR-GRF-014), ОВ-Б-6: округления Single в сплайне курсора ЛАЧХ, Область GRF — окна диаграмм, FR-GRF-001: Пять окон диаграмм, FR-GRF-006: Кривая рисуется только внутри поля, FR-GRF-008 (счёт отдельно от рисования), FR-GRF-009: Размер окна диаграммы и клетка поля (+18 more)

### Community 10 - "Схема главного окна (J)"
Cohesion: 0.15
Nodes (11): j_main.md — построение и рисование структурной схемы системы (блок J), ContrlM.pas (Delphi: перестановка R/N, CalcNLNG, щелчок), Контрольные примеры К-J-1…К-J-4 (структуры R, N, выбор буквы, метки), ОМ-J-2 Геометрия схемы при DPI ≠ 96, ОМ-J-3 Поведение при dx ≤ 0, ОМ-J-5 Кружки сумматоров (в оригинале нет), ОМ-J-6 Порядок наложения при перерисовке растра, Растр схемы (рисуется один раз, далее копируется) (+3 more)

### Community 11 - "Регресс по аудиту оригинала"
Cohesion: 0.10
Nodes (27): Регресс по ошибкам оригинала (TC-AUD), Аудит копии CONTROL (audit.md: A0…A10, B1…B7, C, D, повторный проход), Неприменимые пункты аудита C1, C3, C5, C7, D1–D4, TC-AUD-001: A0 — ошибки плавающей точки не проходят молча, TC-AUD-002: A1 — таблица частот не пустеет после Esc, TC-AUD-003: A2 — отрицательный шаг частот, TC-AUD-004: A3 — запаздывание около 1024 шагов буфера, TC-AUD-005: A4 — один диалог ошибки в годографе (+19 more)

### Community 12 - "Ревью ввода K и решение О-12"
Cohesion: 0.10
Nodes (25): Решение О-12 задания 1.2: NG по первому символу после обрезки пробелов, Q-030: ведущие нули со знаком («-00.5») и «-0», R-1.2-1833: PrepCD C/D sent through output rule vs M-V-014 stored text, R-1.2-319: '-0' as NG example conflicts with TAU-4 normalization, R-1.2-1921: NG rule j (first char) vs k (after Trim) diverge, RV-1.2-k-3: review of k_input_vrt.md (round 3), delphi_port.py: port of ParseNum, NormalizeNum, _ValExt (mpmath Extended), R-1.2-2001: refusal position code undefined; Delphi accepts '.', 'e3', '+5' (+17 more)

### Community 13 - "Сборка B: звенья и Delphi"
Cohesion: 0.11
Nodes (25): Clsyst.pas (сборка системы в Delphi), М-B-004: Отбрасывание старших нулей, М-B-010: Типы звеньев 1, 3–9, 10–18, 20, М-B-011: Тип 2, реальный ПИД, М-B-012: Тип 19, ПИД с фильтром, М-B-014: Подстановка букв A, B, C, D, М-B-015: Тип 21, звено-формула (разбор в тройки N, D, τ), М-B-020: Классификация запаздывания (η = 1e-10) (+17 more)

### Community 14 - "FR окна «Анализ»"
Cohesion: 0.20
Nodes (23): k2_analysis.md — меню «Анализ» и показатели качества (блок K), ANL: Меню «Анализ», Уточнение границы делением пополам, FR-ANL-002: Нули и полюсы, FR-ANL-003: Корневой годограф по K, FR-ANL-009: D-разбиение по одной букве, FR-ANL-010: ЛАЧХ и ЛФЧХ замкнутой системы, FR-ANL-011: Функции чувствительности (+15 more)

### Community 15 - "tracker.py: команды"
Cohesion: 0.24
Nodes (24): cmd_add(), cmd_build(), cmd_decision(), cmd_log(), cmd_mark(), cmd_parity_add(), cmd_parity_set(), cmd_review() (+16 more)

### Community 16 - "FR Рауса и Гурвица"
Cohesion: 0.13
Nodes (22): Устойчивость: Раус, Гурвиц, сетка A×B (спецификация D), FR-ANL-001: Меню «Анализ» и общие правила окон анализа, FR-ANL-008: D-разбиение по двум буквам A и B, FR-MIN-003: Сетка перебора A×B, FR-ROO-002: Число значений A на годографе, FR-RTH-001: Вход в окно «Критерий Рауса» и порядок диалогов, FR-RTH-002: Сетка значений A×B не больше 20×20, FR-RTH-004: Раус по умолчанию: относительный порог, нулевая строка, особые случаи (+14 more)

### Community 17 - "Ревью ввода K, ранние раунды"
Cohesion: 0.09
Nodes (24): R-1.2-309: algorithms written with VCL/GDI calls, R-1.2-1906: residual VCL names and BGR color $FFFF00, RV-1.2-k-1: review of k_input_vrt.md (round 1), R-1.2-502: normalization described by Normalize, not NormalizeNum, R-1.2-503: LetAB counts A/B at f too (LetAB=3, LetABwrhg=1), R-1.2-504: .vrt/JSON refusal reasons not from code, R-1.2-505: startup refusal (MSG-004) vs Open variant (MSG-027) mixed, R-1.2-508: N is number of steps, marks are N+1 (+16 more)

### Community 18 - "tracker.py: даты и служебное"
Cohesion: 0.12
Nodes (10): openpyxl>=3.1, PyYAML>=6.0, atomic_write_text(), dump_yaml(), emit_list(), _empty(), extract_header(), flow() (+2 more)

### Community 19 - "Корни C: методы"
Cohesion: 0.13
Nodes (23): Aberth (1973), Bini (1996), Ehrlich (1967), Higham, ASNA, гл. 1, М-C-001: Поиск корней (общая схема), М-C-003: Корень многочлена степени 1, М-C-004: Степень 2, устойчивая квадратная формула, М-C-010: Нормировка коэффициентов степенью двойки (+15 more)

### Community 20 - "Минимум G: интегралы и tрег"
Cohesion: 0.17
Nodes (16): g_minimum.md: поиск минимума I₁, I₂, tрег (блок G), Контрольные системы S1…S5 (излом |e|, статическая ошибка), Требования FR-MIN-001…012, Интегральные оценки I₁ = ∫|e|dt и I₂ = ∫e²dt, М-G-001: число интервалов по букве, М-G-002: значения узлов и порядок обхода, М-G-004: время регулирования по корням (три критерия), М-G-005: горизонт T и шаг интегрирования (+8 more)

### Community 21 - "FR процесса: запаздывание"
Cohesion: 0.15
Nodes (22): Буфер (кольцо) истории запаздывания, События расчёта и левый/правый пределы сигнала, FR-ANL-007: Фазовый портрет, FR-ANL-012: Весовая функция и переходная характеристика, FR-ANL-013: Переходная характеристика по корням (аналитически), FR-PRC-002: Вход в окно «Процесс регулирования» и порядок диалогов, FR-PRC-003: Длительность процесса и границы осей, FR-PRC-006: Интегрирование РК4 с постоянным шагом (+14 more)

### Community 22 - "Подэтап 1.2 и ВН-01"
Cohesion: 0.14
Nodes (21): 11 мат. спецификаций docs/math (b_scheme … k2_analysis), О-1: история запаздывания по времени стадии (М-F-012), О-13: клетка таблицы не обрезается (М-I-014), О-15: признак «фаза недостоверна» в поисках, О-16: единое правило узлов сеток по A, B, О-17: MSG-011 в узлах D-разбиения, Решения оркестратора О-1…О-17 (10.12.2026), ОМ-B-1: MSG-011 при 1 + K = 0 во всех режимах (+13 more)

### Community 23 - "Глоссарий и оракул mpmath"
Cohesion: 0.13
Nodes (22): Задание 1.5: независимый оракул на mpmath, Замкнутая передаточная функция Φ = RW/(1 + RWH + RG), Пакет oracle/ (poly, scheme, roots, routh, freq, step, integral, nonlinear), Задание 1.6: сценарии использования по методичкам, Скиллы tau-lab-* и tau-dz-* (выдержки из методичек), use-cases.md: сценарии UC-NN, Р-4: дизайн-концепция, Глоссарий (+14 more)

### Community 24 - "ROADMAP и развилки"
Cohesion: 0.11
Nodes (22): Р-5: расширения этапа 7 в 1.0, Р-8: языки интерфейса — русский и английский в 1.0, NFR-MNT-002: Лицензии зависимостей (Apache-2.0), ADR-0001 Сравнение вариантов стека A–M, Что проверить в 2.1 по первоисточникам, Критерий К11: удобство для ИИ-агентов, Критерий К12, Критерий К13: веб-версия (+14 more)

### Community 25 - "«Выбор области» и FR процесса"
Cohesion: 0.13
Nodes (20): FR-FRQ-001: Порядок диалогов при открытии Найквиста, ЛАЧХ и АЧХ, FR-FRQ-002: Разомкнутая система и точка размыкания h или x, FR-FRQ-003: Предобработка перед частотным графиком, FR-FRQ-004: Значение W(jω) и режимы расчёта точки, FR-FRQ-008: Автомасштаб Найквиста и равный масштаб осей, FR-FRQ-009: Критическая точка (−1, 0) на Найквисте, FR-FRQ-010: Полукруг запаса по фазе, FR-FRQ-011: Кривая Попова (+12 more)

### Community 26 - "FR командной строки CLI"
Cohesion: 0.14
Nodes (22): Область CLI — командная строка без окон, Cli.pas (командная строка CONTROL 2), FR-CLI-001: Режим без окон, FR-CLI-002: Синтаксис ключей, FR-CLI-003: Ключ /calc: вариант для расчёта, FR-CLI-004: Ключи /A, /B, /C, /D, FR-CLI-005: Ключи /openpt, /order, /pade, FR-CLI-006: Ключи /wmin, /wmax, /points (+14 more)

### Community 27 - "Режим совместимости и причуды"
Cohesion: 0.13
Nodes (12): Режим совместимости 1.1: Бэрстоу, Паде 2/4, РК4, Основной режим: Аберт–Эрлих + Ньютон, точная задержка, Дорман–Принс с событиями, М-K-133: «0» вместо пустой строки в ползунке, RV-1.7-1: ревью перечня причуд (Р-1), раунд 1, Развилка Р-1: считать правильно, методы 1.1 — в режиме совместимости, NFR-ACC-003: повторять методы и видимое поведение, не биты x87, Определение причуды: падение и потеря данных — ошибка, а не причуда, RV-1.7-2: ревью перечня причуд, раунд 2 — Принять (+4 more)

### Community 28 - "tracker.py: решения"
Cohesion: 0.16
Nodes (18): build_decisions(), build_history(), build_legend(), head(), build_main(), build_parity(), build_reviews(), build_snapshot() (+10 more)

### Community 29 - "FR вывода OUT"
Cohesion: 0.17
Nodes (20): Область OUT — вывод таблиц и рисунков, Файл-признак code.dos (кодировка CP866), Файл таблиц Control.tab, Папка данных пользователя (выходные файлы), FR-GRF-007: Рисование по ходу счёта и блокировка окон, FR-HLP-002: F2: информация о клавишах, FR-OUT-002: Файл таблиц Control.tab: имя и место, FR-OUT-004: Кодировка файла таблиц (+12 more)

### Community 30 - "Ревью K2, раунд 3"
Cohesion: 0.11
Nodes (4): RV-1.2-k2-3: ревью k2_analysis, раунд 3 (Claude Opus 5.5 / high), Решение О-10: определение полосы пропускания по FR-QLT-004, Решение О-9: вещественная форма D + (q + q'p/ω)B для счёта R+, RV-1.2-k2-4: ревью k2_analysis, раунд 4 — Принять

### Community 31 - "CHANGELOG и замечания"
Cohesion: 0.14
Nodes (19): CHANGELOG ТАУ-4, Keep a Changelog + SemVer, Версионирование SemVer (0.x до 1.0.0), Задание 1.7: перечень причуд оригинала, Журнал работ, Очистка общего графа от дублей (0.6), Реестр замечаний и ошибок, R-0.7-17: хранить задания субагентам в docs/briefs (+11 more)

### Community 32 - "Ввод и файлы .vrt (K)"
Cohesion: 0.15
Nodes (17): М-K-139 Сохранение варианта после ползунка, k_input_vrt.md — поля ввода и файл .vrt, Отличия блока V от Delphi (17 пунктов), М-V-001 Грамматика значения (EBNF), М-V-002 Фильтр поля при вводе и вставке, М-V-004 Фиксация: разбор, код отказа, курсор, М-V-006 Три поля «Частоты» → число интервалов N, М-V-007 Поле «Время регулирования» t_рег (+9 more)

### Community 33 - "Ревью этапа 0.4"
Cohesion: 0.13
Nodes (17): Definition of Done (PROCESS), Definition of Ready (PROCESS), R-0.4-10: glossary v and x definitions imprecise, R-0.4-4: regression test per audit error unfulfillable (A0-D4), R-0.4-5: not every substage/stage has reviewer or gate, R-0.4-6: DoR not executable for early substages, R-0.4-7: DoD requires graph update vs graph-only-at-gates rule, R-0.4-8: proof rule (failing test) not applicable to documents (+9 more)

### Community 34 - "Ревью вывода I, О-5"
Cohesion: 0.13
Nodes (18): Q-013: StripCodes пропускает символ после кода, RV-1.2-i-3: review of i_output.md (round 3), R-1.2-1801: three incompatible backslash-stripping rules (floor vs ceil N/2), R-1.2-1802: table cell formatting path undefined (StrF without FmtNum), R-1.2-1803: cursor line and axis labels conflict with h_graph format, R-1.2-1804: Delphi Str double rounding via 18 significant digits, R-1.2-1805: no rule for switching to exponent notation, R-1.2-1807: Delphi Str decimal separator is locale-independent dot (+10 more)

### Community 35 - "FR оболочки UI"
Cohesion: 0.16
Nodes (19): Область UI — запуск, меню, клавиши, сообщения, ContrlM.pas (главное окно), FR-GRF-030: Сетка и толщина линий, FR-HLP-007: Окно «О программе», FR-OUT-001: Диалог вывода таблицы «Проверьте установки», FR-OUT-007: Печать таблицы, FR-UI-001: Порядок запуска программы, FR-UI-002: Запоминание ответов при запуске (+11 more)

### Community 36 - "Double-double и точная сборка"
Cohesion: 0.16
Nodes (17): Dekker (1971), Knuth TAOCP т. 2, Арифметика double-double (TwoSum, TwoProd Деккера, без FMA), Extended (80 бит, x87) в Delphi, М-B-001: Хранение многочлена (по убыванию степеней), М-B-002: Произведение многочленов (свёртка), М-B-006: Значение многочлена в jω (Горнер в double-double с масштабированием), М-B-035: Четыре многочлена сборки P₀, P_G, P_H, P_f, М-B-037: Замкнутая система Φ от f к y (+9 more)

### Community 37 - "Многочлены B/C"
Cohesion: 0.14
Nodes (15): М-B-005: Выравнивание числителя по знаменателю, М-B-033: Прямой коэффициент звена K∞, М-B-060: Действительная степень многочлена, MSG-011: вырождение прямой петли или D ≡ 0 (с причиной), Нейтральная цепочка корней квазимногочлена (Re s → ln|K|/τ_G), ОМ-B-1 (закрыт): MSG-011 при |1+K| < η во всех режимах, ОМ-B-7: предупреждение при K = +1 и τ_G ≥ η, Godgrf.pas (корневой годограф в Delphi) (+7 more)

### Community 38 - "Ревью FR 1.1"
Cohesion: 0.15
Nodes (17): Ревью RV-1.1-1a: качество FR и «Паритета», R-1.1-1 P-HLP-005/006/008 опираются на ветку control2-help вне метки, R-1.1-10 Ссылки «Источник» на заголовки процедур (отложено), R-1.1-2 Предел 50 строк таблиц против TextBufLen = 130 в CONTROL 2, R-1.1-3 Причуды записаны в «Требовании», а не в «Обосновании», R-1.1-5 В «Проверке» FR нет эталона и допуска, R-1.1-7 TC-AUD-004/011 допускают два исхода без режима, Ревью RV-1.1-1b: полнота FR и «Паритета» (+9 more)

### Community 39 - "Ревью минимума G, раунд 3"
Cohesion: 0.17
Nodes (18): Ревью RV-1.2-g-3 (блок G, поиск минимума, раунд 3), Режим совместимости 1.1: РК4 с постоянным шагом + правые прямоугольники, Основной режим: DOPRI5 (rtol 10⁻⁹, atol 10⁻¹²), I₁/I₂ как состояния, Эталон I₁, I₂ для систем S1…S5 (уравнение Ляпунова), MSG-011: вырождение петли (1+K=0, D≡0, N при τ_G=0), R-1.2-1601: нули e как события DOPRI5 для I₁, R-1.2-1602: неверные границы ошибки «почти равных» (М-G-008), R-1.2-1604: история запаздывания по М-F-010/012 (решение О-1) (+10 more)

### Community 40 - "Процесс и правила работы"
Cohesion: 0.19
Nodes (14): Правила для Claude в TAY-4, CONTRIBUTING.md (правила разработки), Отложенная доработка учёта (R-0.5-19…23, R-0.7-10, R-0.7-11), Как ведётся разработка ТАУ-4, Приёмка подэтапа (DoD), Готовность к работе (DoR), Граф знаний: два графа (REA и TAY-4), Оркестратор (Opus 5.5, основная сессия) (+6 more)

### Community 41 - "Политика допусков"
Cohesion: 0.17
Nodes (13): Задание 1.2: математические спецификации, Структура файла спецификации (11 разделов, блоки М-X-NNN), Классы допуска Д-Н, Д-А, Д-Ф, Д-К, Д-Р, Д-Т, Д-Г, Задание 1.3: политика допусков, docs/testing/tolerances.md, quirks.md: записи Q-NNN, варианты И / С / О, Исполнители и ревьюеры — только субагенты Claude Opus 5.5 / high (с 10.12.2026), Р-1: причуды оригинала — исправить всё везде (+5 more)

### Community 42 - "Сравнение стеков 2.1"
Cohesion: 0.22
Nodes (17): Задание 2.1: сравнение стеков, ADR-0001 (черновик выбора стека), Критерии стека: условия О1–О5, оценки К1–К14 (stack-criteria.md), Развилки и решения, Р-0: название TAY-4 (ТАУ-4), Р-2: стек (язык, UI, графики), Р-3: веб-версия, Р-6: лицензия и авторство (+9 more)

### Community 43 - "K2: совместимость"
Cohesion: 0.12
Nodes (15): Отличия блока K от Delphi CONTROL 2, М-K-020 Сетка K годографа (402 значения), М-K-021 Ветви годографа — задача назначения (венгерский метод), М-K-022 Пересечения мнимой оси по каждой ветви, М-K-040 Комплексный коэффициент N(a) — квадратура по гладким кускам, М-K-041 Аналитические проверки N(a) (гармоническая линеаризация), М-K-042 Кривые −1/N(a) и W(jω), пересечения (автоколебания), М-K-043 Устойчивость автоколебаний по счёту R+ вещественной формы (+7 more)

### Community 44 - "FR корней ROO"
Cohesion: 0.16
Nodes (15): Метод Аберта–Эрлиха с уточнением Ньютоном, Метод Бэрстоу–Ньютона (ACM 30б), FR-FRQ-016: ЛФЧХ: фаза по корням, нормировка и сдвиг по фазе, FR-ROO-001: Вход в окно «Корневой годограф» и диалог «Значения», FR-ROO-004: Автомасштаб годографа при первом построении, FR-ROO-005: Корни в режиме совместимости 1.1: Бэрстоу–Ньютон, FR-ROO-006: Корни по умолчанию: Аберт–Эрлих с уточнением Ньютоном, оценки r и s, FR-ROO-008: Прерывание построения годографа по Esc (+7 more)

### Community 45 - "FR: режим совместимости"
Cohesion: 0.19
Nodes (17): Режим совместимости 1.1, Точный множитель запаздывания e^(−jωτ), FR-ANL-004: Диаграмма Николса, FR-FRQ-005: Запаздывание через Паде (режим совместимости 1.1), FR-FRQ-006: Точное запаздывание e^(−jωτ) в частотных характеристиках, FR-FRQ-007: АФХ Найквиста: построение кривой, FR-FRQ-020: Таблица частот: частота среза, FR-FRQ-021: Таблица частот: критические частоты ±180° (+9 more)

### Community 46 - "Ревью процесса F и MSG-011"
Cohesion: 0.15
Nodes (3): RV-1.2-f-3: ревью f_process.md, раунд 3 (Opus), Решение О-1: история запаздывания в РК4 по времени стадии (М-F-012), RV-1.2-f-4: ревью f_process.md, раунд 4

### Community 47 - "Ревью K2, раунд 1"
Cohesion: 0.17
Nodes (3): RV-1.2-k2-1: ревью k2_analysis, раунд 1 (Codex), Скрипт независимой проверки .scratch/k2_analysis_review/verify.py (mpmath 55 знаков), RV-1.2-k2-2: ревью k2_analysis, раунд 2 (GigaChat-4 по частям + оркестратор)

### Community 48 - "FR анализа: обзор"
Cohesion: 0.15
Nodes (16): FR: анализ (RTH, ROO, FRQ, PRC, MIN, ANL, QLT), FR-OUT-021 (экспорт EMF, печать с предпросмотром), scheme-input.md — требования FR-SCH-*, FR-INP-003, Перечень причуд оригинала (подэтап 1.7, развилка Р-1), SRS: спецификация требований ТАУ-4 CONTROL, CONTROL 2 (метка v2-delphi-final), ISO/IEC/IEEE 29148, FR с источником «новое» (+8 more)

### Community 49 - "FR отметок частот"
Cohesion: 0.13
Nodes (11): FR-FRQ-013: Отметки частот на АФХ и значение ω по щелчку, FR-ROO-003: Что строится на корневом годографе, FR-ROO-009: Выбор точки годографа и передача A, B другим окнам, ОВ-Б-13: цвет кружка годографа (заметка против кода), Common.pas (FmtNum, буфер строк, сообщения), FR-CLI-008: Файл /nyquist: АФХ разомкнутой системы, FR-GRF-004: Подписи делений осей, FR-GRF-012: Курсор годографа: метки A и B (+3 more)

### Community 50 - "FR вывода и оболочки: обзор"
Cohesion: 0.18
Nodes (16): output-shell.md — требования FR-OUT, FR-UI, Область HLP — справка и «О программе», ROADMAP CONTROL 2 (CONTROL_src/ROADMAP.md), FR-GRF-026 (несколько маркеров и Δ), FR-HLP-001: F1: контекстная справка, FR-HLP-003: F3: справка по программе, FR-HLP-004 (HTML-справка на двух языках), FR-HLP-005: Подсказки к кнопкам (+8 more)

### Community 51 - "Ревью сборки B, раунды 1–2"
Cohesion: 0.19
Nodes (16): Ревью RV-1.2-b-1: мат. спецификация сборки системы b_scheme.md, Арифметика double-double (TwoSum, TwoProd) для коэффициентов, R-1.2-1 Старший коэффициент типа 2 — сумма K₁T + K₃, шум не обнуляется, R-1.2-11 Переполнение разбиения Вельткампа в TwoProd, R-1.2-2 Горнер в double-double с масштабированием, R-1.2-4 Молчаливое антипереполнение старшего коэффициента, R-1.2-5 Нет сообщения при D ≡ 0 (MSG-011), R-1.2-8 Вывод порога ε₀: только несовпадающие множители (+8 more)

### Community 52 - "Частотные E: граничные случаи"
Cohesion: 0.15
Nodes (12): Граничные случаи частотного расчёта (коды точки 0/1/2, полюс на оси), М-E-001 Выбор функции (Mh, Mx, Φ) и сокращение в начале координат, М-E-002 Комплексный Горнер с масштабированием, М-E-003 Точная задержка и дробь Паде, М-E-004 Модуль, уровень и координаты годографов (Найквист, Попов, ЛАЧХ, АЧХ), М-E-005 Ветвь фазы рациональной функции (развёрнутая фаза по корням), М-E-006 Продолжение фазы при точном запаздывании, М-E-007 Частотные сетки графиков (+4 more)

### Community 53 - "Риски и квадратура N(a)"
Cohesion: 0.15
Nodes (13): Реестр рисков ТАУ-4, РС-01: числа f64 расходятся с Delphi Extended сильнее допусков, РС-02: разрывные результаты переключаются от последнего знака, РС-03: разные ОС дают разные биты (libm, FMA), РС-04: Delphi CE не собирается, а ветку oracle нужно собирать, РС-06: недельные лимиты Opus тормозят ревью уровня 1, РС-07: веб-движки (Tauri) рисуют и печатают по-разному, РС-08: нарушение прав авторов ТАУ-3 в публичном репозитории (+5 more)

### Community 54 - "tracker.py: пункты графика"
Cohesion: 0.13
Nodes (15): 1, 6, end, start, items, fact, fact_dates, id (+7 more)

### Community 55 - "Паде: точность фазы"
Cohesion: 0.19
Nodes (14): М-B-023: Точность дроби Паде (ошибка фазы δφ), М-B-039: Разомкнутая система W_x, точка x, ОМ-B-3: предупреждать ли о малом τ и |s|τ выше границы, Сценарий UC-04: система с запаздыванием, K = 0,4·Kкр, М-C-019: Чувствительность корня s и метка «?», М-C-021: Порядок корней, М-C-040: Таблица корней, содержимое половин, М-C-052: Оценки r, s и метки в совместимости (+6 more)

### Community 56 - "FR входа в минимум"
Cohesion: 0.16
Nodes (14): FR-MIN-001: Вход в «Поиск минимума», FR-UI-008 (снято: дубль FR-MIN-001), FR-FIL-006 Когда вариант записывается, FR-INP-002 Выход из режима ввода, FR-INP-004 Окно «Элемент схемы»: описание типа и листание библиотеки, FR-INP-006 Рисунки характеристик нелинейности, FR-INP-022 Ползунок параметра, FR-INP-024 Ползунок: частота пересчёта и сохранение варианта (+6 more)

### Community 58 - "Скрипты check_links и parity"
Cohesion: 0.24
Nodes (3): anchors(), main(), slug()

### Community 59 - "Паде и эталон golden"
Cohesion: 0.21
Nodes (13): Baker, Graves-Morris, «Padé Approximants», Режим совместимости 1.1, Оракул Delphi (сверка 1.4), golden.txt: эталонные системы Delphi, М-B-021: Многочлен Паде Q_ν (только чётный ν), М-B-036: Характеристический многочлен D = P₀ + P_G + P_H, ОМ-B-2 (закрыт): порядки Паде 2, 4, 6, 8, 10, умолчание 4, Bairstow (1920), ACM Algorithm 30 (+5 more)

### Community 60 - "Раус D: таблица и Штурм"
Cohesion: 0.21
Nodes (11): Контрольные числа для 5.3 (Раус, М-D-005…010), М-D-003 Нули D, степень, нулевые корни (правило ε0), М-D-004 Масштаб p = 2^e q, М-D-005 Строка таблицы Рауса и правило нуля (бегущая оценка δ), М-D-006 Нулевая строка таблицы Рауса, М-D-007 Нулевой первый элемент при ненулевой строке, М-D-008 Точный пересчёт и цепочка Штурма (индекс Коши), М-D-012 Определители Гурвица (Гаусс в double-double, знак/мантисса/порядок) (+3 more)

### Community 61 - "FR файлов FIL"
Cohesion: 0.26
Nodes (13): FR-FIL-001 Старый формат варианта .vrt, FR-FIL-002 Запись .vrt (атомарная замена), FR-FIL-003 Формат JSON «CONTROL 2 variant», FR-FIL-004 Проверка файла при чтении, FR-FIL-005 Выбор формата при записи (.vrt или .json), FR-FIL-010 Открыть вариант и Сохранить как, FR-FIL-011 Последние варианты, FR-INP-005 Выбор типа и признак «Вариант выбран» (+5 more)

### Community 62 - "FR минимума: О-13"
Cohesion: 0.29
Nodes (11): DOPRI5 с локализацией событий, FR-MIN-004: Критерии и их число, FR-MIN-005: Время регулирования по корням (три критерия), FR-MIN-006: Интервал и шаг интегрирования в поиске минимума, FR-MIN-007: Интегралы I₁ и I₂ и выбор лучшего варианта, FR-MIN-008: График ошибки по вариантам, FR-MIN-009: Запаздывание и ошибки прерывают перебор, FR-MIN-011: Таблица результатов поиска минимума (+3 more)

### Community 63 - "FR окон ввода INP"
Cohesion: 0.20
Nodes (11): FR-MIN-002: Диалоги ввода поиска минимума, FR-INP-007 Окно «Параметры»: таблица параметров типа, FR-INP-008 Допустимые знаки в поле значения, FR-INP-009 Проверка и нормализация значения, FR-INP-010 Фиксация ввода и перемещение по таблице, FR-INP-019 Окна «Выберите функцию» и «Время регулирования», FR-INP-020 Вставка из буфера обмена, FR-INP-021 Длинные числа, порядок и запятая (+3 more)

### Community 64 - "FR звеньев SCH"
Cohesion: 0.23
Nodes (12): FR-SCH-011 Звенья высокого порядка с запаздыванием, типы 4, 5, 7, 8, 9, FR-SCH-012 Тип 12, общий многочлен, FR-SCH-013 (запаздывание в R), FR-SCH-014 Типы 13–20 (CONTROL 2), FR-SCH-015 Звено-формула, тип 21, FR-SCH-016 Формула: приведённый вид и запаздывание, FR-SCH-017 Формула: сообщения об ошибках, FR-SCH-018 Проверка звеньев при сборке системы (+4 more)

### Community 65 - "Учёт: tracker README"
Cohesion: 0.18
Nodes (11): R-0.5-3: R-2/R-3 merged in yaml vs separate in DECISIONS, Учёт проекта ТАУ-4 (tracker README), Синхронизация заметок Excel → YAML через скрытый лист _snapshot, Файл занят: Excel не перезаписывается, код выхода 2, Статусы пунктов, серьёзность и статусы замечаний, состояния паритета, Команды tracker.py: build, sync, add, mark, log, review, review-status, decision, parity, calendar, holidays (+3 more)

### Community 66 - "Ревью FR-2 и Р-1"
Cohesion: 0.21
Nodes (3): Решение Р-1: совместимость повторяет только методы, RV-1.2-fr-2: ревью внесения замечаний §11 в FR, раунд 2 (Opus), Решение О-2: «Выбор области» по М-H-011

### Community 67 - "tracker.py: график"
Cohesion: 0.23
Nodes (10): build_schedule(), descendants(), eff_fact(), eff_plan(), eff_status(), grid_weeks(), owner_text(), plan_weeks() (+2 more)

### Community 68 - "Процесс F: DOPRI5 и история"
Cohesion: 0.24
Nodes (9): М-D-013 Устойчивость по Гурвицу и связь с Раусом, Проверка golden.txt: десять секций процесса (golden.py), М-F-010 История точного запаздывания (метод шагов, кольцо C_h), М-F-011 РК4 с постоянным шагом (совместимость 1.1), М-F-012 Дискретная история в совместимости 1.1, М-F-013 Пара Дормана–Принса DOPRI5(4) и контроль шага, М-F-014 Плотный вывод внутри принятого шага, М-F-017 Интегралы I1, I2 и порог шума нулей ошибки (+1 more)

### Community 69 - "Ворота этапа 0"
Cohesion: 0.22
Nodes (10): Ревью RV-0.7-1: ворота этапа 0, R-0.7-1 Устаревший раздел «Граф» в HANDOFF, R-0.7-19 Нагрузка Opus в неделях 2–4 и недельный бюджет, R-0.7-2 Три подэтапа этапа 0 без назначенного ревью, R-0.7-3 Effort ревьюеров не задан явно, R-0.7-4 DoR для 1.2 неисполним по графику, R-0.7-7 Поправки ROADMAP 1.1 требуют подтверждения пользователя, Поправки ROADMAP 1.1 и PROCESS к утверждённому плану (+2 more)

### Community 70 - "Ревью частотных E, раунд 1"
Cohesion: 0.25
Nodes (3): RV-1.2-e-1: ревью e_freq.md, раунд 1, Единое правило сетки (R-1.2-43), RV-1.2-e-2: ревью e_freq.md, раунд 2

### Community 72 - "tracker.py: синхронизация Excel"
Cohesion: 0.18
Nodes (6): autosync(), _cell_text(), _find_col(), merge3(), read_snapshot(), sync_from_xlsx()

### Community 73 - "FR нелинейности и ГЛ"
Cohesion: 0.29
Nodes (9): FR-ANL-005: Описывающая функция нелинейности N, FR-ANL-006: Гармоническая линеаризация: автоколебания, FR-PRC-011: Нелинейность N типов 2–6 и память реле, FR-PRC-012: Нелинейность N типа 7 — полином (снято: дубль FR-SCH-022), FR-PRC-013: Проверка параметров N перед процессом (снято: дубль FR-SCH-022), Нелинейность N: законы, полоса δ = 1e-4 и память, ОВ-Б-9: критерий устойчивости автоколебаний, FR-SCH-022 Нелинейность N, типы 1–7 (+1 more)

### Community 74 - "FR ошибок построения"
Cohesion: 0.24
Nodes (10): FR-FRQ-023: Прерывание и ошибки при построении частотных графиков, FR-PRC-018: Ошибки процесса не блокируют программу, FR-ROO-007: Ошибка сборки на годографе — одно сообщение, Аудит оригинала (notes/audit.md A0–A9, B3–B7), FR-GRF-011: Курсор: перемещение стрелками, FR-GRF-022: Ошибка при счёте диаграммы, FR-OUT-014: Вывод не ломается при сбое, FR-UI-012: F2–F6 действуют только из окон программы (+2 more)

### Community 75 - "Характеристический многочлен и Паде"
Cohesion: 0.22
Nodes (7): FR-SCH-026 Окно «Передаточные функции», FR-SCH-027 Копирование передаточных функций (текст, LaTeX, Mathcad), ОВ-Q-8 Какие причуды влияют на лабораторные по методичкам, Q-003 Раус с абсолютным порогом, Q-032 Абсолютный порог при сокращении p, NFR-USE-002: Формулы, Критерий К5

### Community 76 - "Ревью этапа 0.5"
Cohesion: 0.31
Nodes (8): docs/tracker/.backup (created by backup-before-edit plugin), R-0.5-1: rebuild without sync erases user comments, R-0.5-2: sync overwrites YAML edits with stale Excel, Claude Code plugin backup-before-edit, merge3 conflict merge "YAML | Excel: ...", R-0.5-19: corrupt xlsx blocks all commands, R-0.5-20: print title rows not repeated, Hidden sheet _snapshot (veryHidden) for 3-way merge

### Community 77 - "Ревью частотных E, раунд 3"
Cohesion: 0.29
Nodes (3): RV-1.2-e-3: ревью e_freq.md, раунд 3 (Opus), Решение О-3: порядок панели запасов до 60, RV-1.2-e-4: ревью e_freq.md, раунд 4

### Community 79 - "Задание 1.1"
Cohesion: 0.31
Nodes (8): Задание 1.1: функциональные требования и «Паритет», Регресс по аудиту TC-AUD (audit-regress.md), Распределение исполнителей А, Б, В и сведение Г, Области FR (SCH, INP, FIL, RTH, ROO, FRQ, PRC, MIN, ANL, QLT, GRF, OUT, CLI, HLP, UI), График работ ТАУ-4_график.xlsx, Лист «Паритет», audit.md — ошибки оригинала (A0–A10, B, C, D), 1.1 Требования FR и «Паритет»

### Community 80 - "FR выбора звена"
Cohesion: 0.25
Nodes (9): FR-INP-003 Выбор звена щелчком по букве, FR-INP-012 Буквы A–D вместо чисел, FR-INP-014 Окно «Значения»: какие строки показываются, FR-INP-015 Окно «Значения»: ввод, запоминание, C и D, FR-INP-016 Общие значения A и B и числа шагов, FR-SCH-028 Подстановка букв при сборке системы, ОВ-А-8 C и D из файла в линейных звеньях, Q-022 Флаг «изменено» сбрасывается при показе (+1 more)

### Community 81 - "Ревью этапа 0.2"
Cohesion: 0.33
Nodes (7): Delphi CONTROL_src frozen repo / branch oracle, golden2.txt (rejected, replaced by oracle fixtures 1.4), PutAt padding erratum (L+Pos-1), R-0.2-1: PLAN.md claims items moved to ROADMAP that were rejected (golden2.txt, discrete systems), R-0.2-2: notes/i_output.md PutAt formula still wrong, Tag v2-delphi-final (d5ca350), R-0.2-9: mixed CRLF/LF in i_output.md line 223

### Community 82 - "Delphi заморожена"
Cohesion: 0.32
Nodes (8): Delphi-версия заморожена (v2-delphi-final), живёт только ветка oracle, Точная копия 1.1 (метка v1.1-exact), CONTROL 2 (Delphi, метка v2-delphi-final), golden.txt (1565 эталонных значений), 1.4 Оракул Delphi, не зависящий от языка (fixtures/), CONTROL (оригинал ТАУ-3), Учебный пакет ТАУ-3 (Лозинский, Берщанский, 2005), ТАУ-4 (TAY-4) — CONTROL

### Community 83 - "Р-1 и эталон mpmath"
Cohesion: 0.32
Nodes (7): Решение Р-1: причуды исправлены, эталон mpmath, Основной режим ТАУ-4, Эталон mpmath (проверка 1.5), NFR-ACC-004: нет молчаливой потери точности, М-C-022: Состояние поиска корней, ОМ-C-3: сообщение при «НетСходимости», Состояние «НетСходимости»

### Community 84 - "K2: фазовый портрет"
Cohesion: 0.25
Nodes (8): М-K-050 Интервал процесса T для фазового портрета, М-K-051 Траектории фазового портрета y, dy/dt, М-K-052 Начальные состояния и масштаб u, М-K-080 Единичная ступенька для весовой функции, М-K-081 Весовая функция w(t) и площадь, М-K-082 Аналитическая переходная по корням (вычеты), М-K-083 Отказы аналитической переходной, М-K-084 Сверка аналитической и численной h(t)

### Community 85 - "Оси Delphi Coords"
Cohesion: 0.32
Nodes (5): Coords.pas (NiceAxis, DrawAxes, DrawLogGrid), FR-GRF-002: Поле диаграммы, сетка и рамка, FR-GRF-003: Подбор осей по диапазону (NiceAxis), FR-GRF-025 (оси 1–2–5 в основных диаграммах), Оракул Delphi (ветка oracle, подэтап 1.4)

### Community 86 - "Числа совместимости UC"
Cohesion: 0.43
Nodes (8): ОВ-UC-8 Числа режима совместимости 1.1 для UC не посчитаны, Паде 2/4 для запаздывания в режиме совместимости 1.1, UC-04 Запаздывание: запасы устойчивости и τкр (ЛР-3 ч.2), Режим совместимости 1.1 (NFR-ACC-003: Бэрстоу, Паде 2/4, РК4), Q-032 Причуда: абсолютный порог η при сокращении p, R-1.2-13 ОВ-UC-8 по UC-04 закрыт только при одном τ, R-1.2-3 Абсолютный порог η в совместимости — причуда, а не метод, R-1.2-163 Старые числа UC-04 в §7, нет строки τ = 0

### Community 87 - "FR структуры процесса"
Cohesion: 0.33
Nodes (7): FR-PRC-004: Структура процесса и сигналы схемы, FR-PRC-005: Недопустимое сочетание R и G (снято: дубль FR-SCH-019), FR-INP-023 Ползунок: допустимость значения и откат, FR-SCH-001 Структурная схема в главном окне, FR-SCH-004 Порядок блоков R и N, FR-SCH-005 Выбор порядка R и N, FR-SCH-019 Допустимое сочетание коэффициентов R и G (MSG-011)

### Community 88 - "Решение О-4: семейство кривых"
Cohesion: 0.29
Nodes (6): FR-GRF-028: Закрепление кривых и легенда, FR-GRF-029: Семейство кривых по A, FR-OUT-018: Копирование картинки диаграммы в буфер обмена, FR-OUT-019: Сохранение диаграммы в файл PNG, FR-UI-016: Копирование текста сообщения, GraphTools.pas (зум, закрепление, PNG, CSV — CONTROL 2)

### Community 89 - "FR варианта при запуске"
Cohesion: 0.33
Nodes (7): FR-FIL-007 Вариант при запуске, FR-FIL-008 Папка данных и переносной режим, FR-FIL-009 Новый вариант, FR-SCH-008 Вариант по умолчанию, NFR-PLT-003: Запуск без прав администратора, Критерий К7, Критерий О3

### Community 90 - "Решение Р-2: стек"
Cohesion: 0.38
Nodes (4): Шкала оценок 0–5, Набор весов «Упор на расчёт», Рекомендуемый набор весов (утверждён 03.11.2026), Набор весов «Упор на показ»

### Community 91 - "Мини-CI на трёх ОС"
Cohesion: 0.43
Nodes (7): R-0.7-6 Мини-CI на трёх ОС зависит от публикации на GitHub (Р-0, Р-6), Ревью RV-1.0-1: NFR и веса критериев выбора стека (Р-9), R-1.0-1 Сужение macOS 13+ до Apple Silicon (вопрос В-3), R-1.0-2 NFR-PLT-004: экран 1366×768 и масштаб 200 %, R-1.0-8 О4: платные LTS Qt не отсев, а штраф, R-1.0-9 Шум замеров бюджетов на общем раннере CI, Веса критериев выбора стека К1–К14 и отсевы О1–О5

### Community 93 - "Узлы сеток (О-16)"
Cohesion: 0.47
Nodes (4): М-D-001 Число узлов по букве (точная дробь, половина к чётному), М-D-002 Значения узлов A_i=A0+i·h и порядок обхода сетки, М-E-008 Отметки, полукруг и курсор, М-F-002 Число интервалов и выдача (точные рациональные a, b, h)

### Community 94 - "Раус: итог R+ R0"
Cohesion: 0.33
Nodes (3): М-D-009 Итог Рауса (R+, R0) и проверка звёздочки близости к оси, М-D-010 Содержимое клетки таблицы (число, «*», «В», «-»), М-D-011 Состояние устойчивости для строки состояния

### Community 95 - "Процесс: начальные условия"
Cohesion: 0.40
Nodes (5): М-F-003 Начало и память (начальные условия, память N), М-F-008 Нелинейности типов 1…7 (реле, зоны, гистерезис, полином), М-F-009 Нелинейности типов 8…12 (насыщение, зона, квантование, люфт, таблица), М-F-015 Поверхности событий, М-F-016 Локализация событий, память и дребезг

### Community 96 - "Решение О-5: косые черты"
Cohesion: 0.40
Nodes (4): FR-GRF-005: Названия осей диаграмм, FR-OUT-006: Коды оформления в файле таблицы, FR-OUT-017: Оформление текста: индексы, степени, греческие буквы, GrText.pas (коды оформления текста)

### Community 97 - "Процесс: воздействия"
Cohesion: 0.40
Nodes (4): М-F-006 Детерминированные воздействия (типы 1…10), М-F-007 Воспроизводимые последовательности (ЛКГ типа 5, хеш типа 10), М-F-018 Производная выхода, переходная и весовая функции, Сверка временных показателей сценариев UC-02, 04…07, 09

### Community 98 - "K2: ползунок, знаки"
Cohesion: 0.40
Nodes (5): М-K-132 Число значащих цифр ползунка, М-K-133 Запись значения ползунка строкой параметра, М-K-135 Интервал между пересчётами ползунка, М-K-136 Порядок пересчёта окон и устаревание, М-K-137 Проверка значения ползунка и откат

### Community 99 - "Каталог сообщений MSG"
Cohesion: 0.40
Nodes (5): Каталог сообщений MSG, R-1.1-104 Пропущенное поведение ползунка параметра (LiveSlider), R-1.1-105 Нет сообщений окон «Анализ» и CLI в каталоге, R-1.1-15 Перенос значения ползунка на край: ОВ-А-16, R-1.2-159 MSG-013 по числителю выбранного канала

### Community 100 - "Шаблоны задания и требования"
Cohesion: 0.40
Nodes (4): Subagent task brief template, Шаблон требования (templates/requirement.md), Области FR: SCH, INP, RTH, ROO, FRQ, PRC, MIN, ANL, QLT, GRF, OUT, FIL, CLI, HLP, UI, Блок FR: требование, обоснование, источник, приоритет, проверка, паритет, подэтап

### Community 101 - "tracker.py: исключения"
Cohesion: 0.50
Nodes (3): build_xlsx(), check_lock(), LockedError

### Community 102 - "FR типа 2, ПИД"
Cohesion: 0.50
Nodes (3): FR-SCH-010 Тип 2, реальный ПИД, Сверка пометок «причуда → 1.7», Q-029 Тип 2: проверка букв у чужих параметров

## Ambiguous Edges - Review These
- `FR-FIL-011 Последние варианты` → `Q-028 Несколько отмеченных * записей одной буквы`  [AMBIGUOUS]
  docs/requirements/quirks.md · relation: references
- `R-1.2-404: формула |M| = 10^(L/20)` → `R-1.2-1711: ОМ-H-013 (фаза −360/−450) — ложная тревога`  [AMBIGUOUS]
  docs/reviews/RV-1.2-h-3.md · relation: conceptually_related_to

## Knowledge Gaps
- **257 isolated node(s):** `CONTRIBUTING.md (правила разработки)`, `Ветки: main, feat/, fix/, docs/`, `Conventional Commits`, `Версионирование SemVer (0.x до 1.0.0)`, `Правила кода (линтер, ссылка на мат. спецификацию, каталог ошибок, локализация)` (+252 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 373 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **30 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `k2_analysis.md — меню «Анализ» и показатели качества (блок K)` connect `FR окна «Анализ»` to `Ревью сборки B и Рауса D`, `Анализ K2: корни и замкнутая система`, `Оси, процесс и минимум (H/F/G)`, `Корни C и их ревью`, `Вывод чисел и таблиц (I)`, `FR Рауса и Гурвица`, `Минимум G: интегралы и tрег`, `FR процесса: запаздывание`, `Глоссарий и оракул mpmath`, `Ревью K2, раунд 3`, `Ввод и файлы .vrt (K)`, `Сравнение стеков 2.1`, `K2: совместимость`, `FR: режим совместимости`, `Ревью K2, раунд 1`, `Частотные E: граничные случаи`, `FR нелинейности и ГЛ`, `Ревью частотных E, раунд 3`, `K2: фазовый портрет`, `Процесс: воздействия`?**
  _High betweenness centrality (0.198) - this node is a cross-community bridge._
- **What connects `CONTRIBUTING.md (правила разработки)`, `Ветки: main, feat/, fix/, docs/`, `Conventional Commits` to the rest of the system?**
  _257 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Ревью сборки B и Рауса D` be split into smaller, more focused modules?**
  _Cohesion score 0.05251141552511415 - nodes in this community are weakly interconnected._
- **Why does `Развилки и решения` connect `Сравнение стеков 2.1` to `Ввод и файлы .vrt (K)`, `Ревью этапа 0.4`, `Ревью сборки B и Рауса D`, `Ревью осей H и вывода I`, `Корни C и их ревью`, `Процесс и правила работы`, `Политика допусков`, `Ревью этапа 0.5`, `FR окна «Анализ»`, `FR анализа: обзор`, `Подэтап 1.2 и ВН-01`, `Глоссарий и оракул mpmath`, `ROADMAP и развилки`, `CHANGELOG и замечания`?**
  _High betweenness centrality (0.178) - this node is a cross-community bridge._
- **Should `Ревью осей H и вывода I` be split into smaller, more focused modules?**
  _Cohesion score 0.05868118572292801 - nodes in this community are weakly interconnected._

### Low-confidence Hints
_AMBIGUOUS edges — the extractor was unsure. Verify before acting on these._

- **What is the exact relationship between `FR-FIL-011 Последние варианты` and `Q-028 Несколько отмеченных * записей одной буквы`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `R-1.2-404: формула |M| = 10^(L/20)` and `R-1.2-1711: ОМ-H-013 (фаза −360/−450) — ложная тревога`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._