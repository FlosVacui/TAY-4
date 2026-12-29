//! Приёмочные случаи из `docs/design/mockups/3.5-a/labels.md`.

mod common;

use common::{Field, check, label, point};
use tay4_figure::{Marker, Placement, Reason, Rect, Side, Strip};

fn done(field: &Field) -> Placement {
    let done = field.place();
    check(field, &done);
    assert_eq!(done, field.place(), "тот же вход — тот же ответ");
    done
}

fn ids(done: &Placement) -> Vec<&str> {
    done.placed.iter().map(|p| p.id.as_str()).collect()
}

fn missed(done: &Placement) -> Vec<(&str, Reason)> {
    done.missed.iter().map(|m| (m.id.as_str(), m.reason)).collect()
}

/// Чистое поле: первое направление — справа сверху, просвет до отметки 6.
#[test]
fn an_empty_field_takes_the_first_direction() {
    let mut field = Field::new(400.0, 300.0);
    (field.grid_x, field.grid_y) = (Vec::new(), Vec::new());
    field.mark(label("a", 3, point(200.0, 125.0), "ω = 1"));
    let done = done(&field);
    let [a] = &done.placed[..] else { panic!() };
    let near = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert_eq!((a.rect.x, a.rect.y + a.rect.height), (200.0 + near, 125.0 - near));
    assert!(a.leader.is_empty());
}

/// Порядок направлений у края: каждый угол поля — своя сторона.
#[test]
fn corners_turn_the_label_inwards() {
    for (x, y, right, above) in [
        (9.0, 290.0, true, true),
        (390.0, 290.0, false, true),
        (9.0, 9.0, true, false),
        (390.0, 9.0, false, false),
    ] {
        let mut field = Field::new(400.0, 300.0);
        field.mark(label("a", 1, point(x, y), "полюс"));
        let done = done(&field);
        let r = &done.placed[0].rect;
        assert_eq!((r.x > x, r.y < y), (right, above), "{x} {y}");
    }
}

/// Чистое место важнее близости: линия справа сверху уводит подпись, а когда
/// все места вплотную закрывают линии — нужна выноска.
#[test]
fn a_clean_place_wins() {
    let mut field = Field::new(400.0, 300.0);
    (field.grid_x, field.grid_y) = (Vec::new(), Vec::new());
    field.mark(label("a", 3, point(200.0, 125.0), "ω = 1"));
    field.lines.push(vec![200.0, 125.0, 300.0, 25.0]);
    let r = done(&field).placed[0].rect;
    assert!(r.x < 200.0 && r.y < 125.0, "слева сверху: {r:?}");
    // Сетка решает только между одинаково чистыми местами
    field.grid_x = vec![180.0];
    let r = done(&field).placed[0].rect;
    assert!(r.x > 200.0 && r.y > 125.0, "справа снизу: {r:?}");
    field.grid_x.clear();
    // Частокол вокруг отметки, свободно только дальше
    field.lines =
        (-6..=6).map(|i| 200.0 + 8.0 * f64::from(i)).map(|x| vec![x, 90.0, x, 160.0]).collect();
    let far = done(&field);
    assert!(!far.placed[0].leader.is_empty(), "{far:?}");
}

/// Экстремум: сначала свободная сторона.
#[test]
fn an_extremum_prefers_its_free_side() {
    let mut field = Field::new(400.0, 300.0);
    field.mark(label("min", 2, point(200.0, 125.0), "A = 1")).free = Some(Side::Below);
    assert!(done(&field).placed[0].rect.y > 125.0);
    field.labels[0].free = Some(Side::Above);
    assert!(done(&field).placed[0].rect.y < 125.0);
}

/// Пять кривых по шесть отметок: сравнение вошло целиком, остальное — с местом
/// или с причиной.
#[test]
fn five_curves_with_six_marks_each() {
    let mut field = Field::spirals(560.0, 420.0, 5, 1200, 6);
    let critical = label("critical", 1, point(250.0, 189.0), "\u{2212}1");
    field.mark(critical);
    let done = done(&field);
    let shown = ids(&done);
    assert_eq!(shown[0], "critical", "критическая — первой");
    // Внутри свёртка чистого места нет: последние частоты остались без подписи, но названы
    for m in 1..=4 {
        assert!(shown.contains(&format!("w0-{m}").as_str()), "{m}: {:?}", done.missed);
    }
    assert!(done.missed.iter().all(|m| !m.required));
}

/// Близкие критические точки: обе подписаны, отметки друг друга не закрыты.
#[test]
fn close_critical_points() {
    let mut field = Field::spirals(560.0, 420.0, 2, 800, 0);
    field.mark(label("critical", 1, point(200.0, 189.0), "\u{2212}1"));
    field.mark(label("cross", 2, point(209.0, 190.0), "ω = 1,6714"));
    field.mark(label("cut", 2, point(206.0, 196.0), "ω = 1,5902"));
    assert_eq!(done(&field).placed.len(), 3);
}

/// Единственное чистое место — за линией. Выноска пересекает её, а не подпись
/// закрывает; есть путь без пересечений — длиннее, но он лучше.
#[test]
fn a_leader_crosses_data_only_without_a_clean_path() {
    let mut field = Field::new(400.0, 300.0);
    field.mark(label("a", 2, point(200.0, 150.0), "ω = 1,6714"));
    let (l, t, r, b) = (170.0, 120.0, 230.0, 180.0);
    field.lines = vec![vec![l, t, r, t, r, b, l, b, l, t]];
    let shut = done(&field).placed[0].clone();
    // И она самая короткая: длиннее — столько же пересечений
    assert!(!shut.leader.is_empty() && shut.rect.x > r && shut.rect.x < r + 10.0, "{shut:?}");
    // В рамке — ворота сверху
    field.lines = vec![vec![190.0, t, l, t, l, b, r, b, r, t, 210.0, t]];
    let open = done(&field).placed[0].clone();
    assert!(open.leader.len() == 3 && open.rect.y + open.rect.height < t, "{open:?}");
}

/// Точка в гуще отметок: по правилам выноски нет. Обязательной она разрешена вкось и
/// рядом с отметками, второстепенная не входит.
#[test]
fn a_required_label_gets_out_of_a_crowd() {
    let mut field = Field::new(400.0, 300.0);
    for i in 0..12 {
        let turn = f64::from(i) * std::f64::consts::TAU / 12.0;
        let (c, s) = (tay4_core::math::cos(turn), tay4_core::math::sin(turn));
        field.markers.push(Marker { at: point(200.0 + 30.0 * c, 150.0 + 30.0 * s), radius: 5.0 });
        let line = |r: f64| [200.0 + r * c, 150.0 + r * s];
        field.lines.push([line(20.0), line(50.0)].concat());
    }
    field.mark(label("critical", 1, point(200.0, 150.0), "\u{2212}1"));
    assert_eq!(done(&field).placed[0].leader.len(), 3);
    field.labels[0].priority = 3;
    assert_eq!(missed(&done(&field)), [("critical", Reason::NoRoom)]);
}

/// Чистого места нет нигде: обязательная стоит поверх линии, а если есть полоса —
/// уходит туда; второстепенная не входит.
#[test]
fn the_last_resort_is_for_the_required() {
    let mut field = Field::new(400.0, 300.0);
    field.lines = (0..40).map(|i| 10.0 * f64::from(i)).map(|x| vec![x, 0.0, x, 300.0]).collect();
    field.mark(label("a", 2, point(200.0, 150.0), "ω = 1,6714"));
    assert!(done(&field).placed[0].leader.is_empty());
    field.strip = Strip::Auto;
    assert_eq!(done(&field).placed[0].number, Some(1));
    (field.strip, field.labels[0].priority) = (Strip::Off, 3);
    assert_eq!(missed(&done(&field)), [("a", Reason::NoRoom)]);
}

/// Два курсора на одном узле: общий якорь, раздельные строки; первым место
/// берёт активный.
#[test]
fn two_cursors_on_one_node() {
    let mut field = Field::new(400.0, 300.0);
    field.mark(label("first", 2, point(200.0, 125.0), "1: ω = 1,671"));
    field.mark(label("second", 2, point(200.0, 125.0), "2: ω = 1,671")).active = true;
    assert_eq!(ids(&done(&field)), ["second", "first"]);
}

/// Скачок: подписи обоих пределов стоят порознь, вертикаль не закрыта.
#[test]
fn a_jump_keeps_both_sides() {
    let mut field = Field::new(400.0, 300.0);
    field.lines.push(vec![0.0, 200.0, 200.0, 200.0, 200.0, 80.0, 400.0, 80.0]);
    for (id, y) in [("before", 200.0), ("after", 80.0)] {
        field.mark(label(id, 1, point(200.0, y), "скачок"));
    }
    let done = done(&field);
    assert_eq!(done.placed.len(), 2);
    for Rect { x, y, width, height } in done.placed.iter().map(|p| p.rect) {
        let beside = x > 204.0 || x + width < 196.0;
        assert!(beside || y + height < 76.0 || y > 204.0, "{done:?}");
    }
}

/// Полюс и граница недостоверной фазы: точки без отметки, линия разорвана.
#[test]
fn a_pole_and_a_doubtful_phase() {
    let mut field = Field::new(700.0, 200.0);
    let up = [
        0.0,
        150.0,
        300.0,
        140.0,
        340.0,
        8.0,
        f64::NAN,
        f64::NAN,
        350.0,
        8.0,
        390.0,
        140.0,
        700.0,
        170.0,
    ];
    field.lines.push(up.to_vec());
    for (id, at, text) in
        [("pole", point(340.0, 8.0), "полюс"), ("phase", point(390.0, 140.0), "фаза недостоверна")]
    {
        let mut own = label(id, 1, at, text);
        own.radius = 0.0;
        field.labels.push(own);
    }
    assert_eq!(done(&field).placed.len(), 2);
}

/// Процесс без установления: причина вместо времени — тоже обязательная подпись.
#[test]
fn a_process_that_does_not_settle() {
    let mut field = Field::new(700.0, 300.0);
    let wave = (0..700).flat_map(|x| {
        let x = f64::from(x);
        [x, 150.0 - 0.2 * x * tay4_core::math::sin(x / 15.0)]
    });
    field.lines.push(wave.collect());
    field.mark(label("peak", 2, point(674.0, 16.0), "y_max = 2,0408")).free = Some(Side::Above);
    field.mark(label("settling", 2, point(696.0, 150.0), "за время расчёта не установился"));
    let done = done(&field);
    assert!(done.missed.is_empty(), "{done:?}");
}

/// Длинные русские и английские единицы: не помещается — названо, а не обрезано.
#[test]
fn long_units() {
    let texts = [
        "частота среза ω = 0,000012345 радиан в секунду",
        "gain crossover ω = 0.000012345 radians per second",
    ];
    for text in texts {
        let mut wide = Field::new(700.0, 300.0);
        wide.mark(label("long", 2, point(350.0, 150.0), text));
        assert_eq!(done(&wide).placed.len(), 1);
        let mut tight = Field::new(200.0, 300.0);
        tight.mark(label("long", 2, point(100.0, 150.0), text));
        assert_eq!(missed(&done(&tight)), [("long", Reason::TooLong)]);
    }
}

/// Во время жеста — только обязательные и только вплотную; прочее ждёт.
#[test]
fn a_gesture_keeps_the_required_only() {
    let mut field = Field::spirals(560.0, 420.0, 3, 800, 6);
    field.mark(label("critical", 1, point(250.0, 189.0), "\u{2212}1"));
    field.moving = true;
    let moving = done(&field);
    assert_eq!(ids(&moving), ["critical"]);
    assert_eq!(moving.missed.len(), 18);
    assert!(moving.missed.iter().all(|m| m.reason == Reason::Moving));
    field.moving = false;
    assert!(done(&field).placed.len() > 6);
}

/// Точка за краем подписи не получает: показывать на неё нечем.
#[test]
fn points_outside_are_named() {
    let mut field = Field::new(400.0, 300.0);
    field.mark(label("out", 1, point(401.0, 10.0), "полюс"));
    assert_eq!(missed(&done(&field)), [("out", Reason::Outside)]);
}

/// Поле, где обязательным текстам тесно: свободна одна полоска.
fn crowded(height: f64, count: u32) -> Field {
    let mut field = Field::new(420.0, height);
    field.busy = vec![Rect { x: 0.0, y: 60.0, width: 420.0, height: height - 60.0 }];
    for i in 0..count {
        let at = point(24.0 + 40.0 * f64::from(i), 40.0);
        field.mark(label(&format!("m{i}"), 2, at, &format!("критическое усиление {i}"))).point = i;
    }
    field.mark(label("extra", 3, point(400.0, 40.0), "ω = 1"));
    field
}

/// Полоса пояснений включается один раз, номера ведут к текстам.
#[test]
fn the_strip_takes_what_did_not_fit() {
    let mut field = crowded(320.0, 9);
    let off = done(&field);
    assert!(off.missed.iter().any(|m| m.required && m.reason == Reason::NoRoom), "{off:?}");
    assert!(off.strip.is_none());
    field.strip = Strip::Auto;
    let auto = done(&field);
    let strip = auto.strip.as_ref().unwrap();
    assert!(auto.missed.iter().all(|m| !m.required), "{auto:?}");
    assert!(strip.height > 0.0 && 320.0 - strip.height >= 200.0);
    // Поле уменьшили на полосу — вторая расстановка её не наращивает
    let mut fixed = crowded(320.0 - strip.height, 9);
    fixed.strip = Strip::Fixed { height: strip.height };
    assert_eq!(done(&fixed).strip.unwrap().height, strip.height);
}

/// Полю остаётся не меньше 200 точек: дальше — явный отказ.
#[test]
fn the_strip_never_eats_the_field() {
    let mut field = crowded(236.0, 9);
    field.strip = Strip::Auto;
    let done = done(&field);
    assert!(done.strip.as_ref().is_some_and(|s| 236.0 - s.height >= 200.0), "{done:?}");
    assert!(done.missed.iter().any(|m| m.required && m.reason == Reason::StripFull), "{done:?}");
    let mut low = crowded(210.0, 9);
    low.strip = Strip::Auto;
    assert!(low.place().strip.is_none());
}

/// Частота сетки у пяти серий подписана один раз: у первой, где есть место.
#[test]
fn one_event_is_named_once() {
    let mut field = Field::spirals(560.0, 420.0, 5, 1200, 6);
    for own in &mut field.labels {
        own.event = Some(own.point.to_string());
    }
    let done = done(&field);
    assert_eq!(done.placed.len(), 6);
    assert!(done.missed.iter().all(|m| m.reason == Reason::Repeated));
}

/// Очередь равных: активный курсор, выбранная серия, порядок серий и точек.
#[test]
fn equals_wait_in_line() {
    let mut field = Field::new(400.0, 300.0);
    for id in ["plain", "early", "selected", "cursor"] {
        let own = field.mark(label(id, 3, point(200.0, 125.0), "ω = 1"));
        (own.series, own.point) = (2, 7);
    }
    field.labels[1].point = 3;
    (field.labels[2].selected, field.labels[2].series) = (true, 5);
    (field.labels[3].active, field.labels[3].series) = (true, 9);
    assert_eq!(ids(&done(&field)), ["cursor", "selected", "early", "plain"]);
}

/// Порядок восьми направлений: чистое место — первое по списку. Сетка и опорные
/// линии решают между местами, где линий данных поровну.
#[test]
fn directions_follow_the_list() {
    let mut field = Field::new(400.0, 300.0);
    (field.grid_x, field.grid_y) = (Vec::new(), Vec::new());
    field.mark(label("a", 3, point(200.0, 125.0), "ω = 1"));
    let side = |field: &Field| {
        let r = done(field).placed[0].rect;
        (r.x > 200.0, r.y > 125.0, r.x + r.width < 200.0)
    };
    let (above, below) = (vec![150.0, 112.0, 250.0, 112.0], vec![150.0, 138.0, 250.0, 138.0]);
    assert_eq!(side(&field), (true, false, false), "справа сверху");
    field.lines = vec![above.clone()];
    assert_eq!(side(&field), (true, true, false), "справа снизу раньше, чем слева снизу");
    field.lines.push(vec![230.0, 130.0, 230.0, 160.0]);
    assert_eq!(side(&field), (false, true, true), "слева снизу");
    field.lines.clear();
    field.guides = vec![above];
    assert_eq!(side(&field), (true, true, false), "опорная линия весит");
    // Ось тяжелее любого числа линий сетки
    field.grid_y = vec![120.0, 125.0, 136.0];
    assert_eq!(side(&field), (true, true, false), "ось важнее сетки");
    field.guides.clear();
    field.grid_y = vec![112.0];
    assert_eq!(side(&field), (true, true, false), "горизонталь сетки весит");
    field.lines = vec![below];
    assert_eq!(side(&field), (true, false, false), "линия данных весит больше сетки");
}

/// Свободно только за длинным коридором: выноска не длиннее 96 в малом поле и 160 в
/// широком, и обязательная подпись тоже.
#[test]
fn a_leader_is_never_longer_than_allowed() {
    let mut field = Field::new(500.0, 300.0);
    let wall = |y| Rect { x: 0.0, y, width: 190.0, height: 140.0 };
    field.busy = vec![wall(0.0), wall(160.0)];
    field.mark(label("far", 2, point(60.0, 150.0), "полюс"));
    assert_eq!(missed(&done(&field)), [("far", Reason::NoRoom)]);
    field.reach = 160.0;
    let leader = done(&field).placed[0].leader.clone();
    assert!(leader[leader.len() - 1].x - leader[0].x > 96.0, "{leader:?}");
}

/// Окно, куда подпись входит только при длине через 8. Его ищут для своей подписи, а
/// для частоты сетки — нет: её подпишет другая серия.
#[test]
fn a_narrow_window_is_found() {
    let mut field = Field::new(500.0, 300.0);
    let wall = |y| Rect { x: 0.0, y, width: 190.0, height: 140.0 };
    field.busy = vec![wall(0.0), wall(160.0)];
    field.reach = 160.0;
    field.mark(label("a", 3, point(60.0, 150.0), "полюс"));
    // Концы выносок: 60 + 4 + 2 + 12 + 16k, до стен — 6
    let free = done(&field).placed[0].rect;
    assert_eq!(free.x, 206.0);
    field.labels[0].at.x += 4.0;
    field.markers[0].at.x += 4.0;
    let x = 210.0 + free.width;
    field.busy.push(Rect { x, y: 0.0, width: 500.0 - x, height: 300.0 });
    assert_eq!(done(&field).placed[0].rect.x, 202.0);
    field.labels[0].event = Some("f1".into());
    assert_eq!(missed(&done(&field)), [("a", Reason::NoRoom)]);
}

/// Вершина у самого верха: выноска идёт вбок, подпись сдвинута в поле.
#[test]
fn a_label_at_the_edge_is_shifted_inwards() {
    let mut field = Field::new(400.0, 300.0);
    field.lines = vec![vec![100.0, 60.0, 200.0, 10.0, 300.0, 60.0]];
    field.mark(label("max", 2, point(200.0, 10.0), "ω = 1,6714"));
    let one = done(&field).placed[0].clone();
    assert!(one.rect.y == 6.0 && one.leader.len() == 2, "{one:?}");
}

/// Точка на оси: выноска вдоль оси слилась бы с ней.
#[test]
fn a_leader_never_runs_along_its_own_axis() {
    let mut field = Field::new(400.0, 300.0);
    field.guides = vec![vec![0.0, 150.0, 400.0, 150.0]];
    field.lines = vec![vec![180.0, 120.0, 180.0, 180.0], vec![215.0, 120.0, 215.0, 180.0]];
    field.mark(label("a", 2, point(200.0, 150.0), "ω = 1,6714"));
    let one = done(&field).placed[0].clone();
    assert_eq!(one.leader.len(), 3, "{one:?}");
}

/// Запись длиннее строки полосы не обрезается: полосы нет, причина названа.
#[test]
fn a_long_entry_is_refused() {
    let mut field = Field::new(200.0, 400.0);
    field.strip = Strip::Auto;
    field.mark(label("long", 2, point(100.0, 150.0), "за время расчёта не установился"));
    let done = done(&field);
    assert_eq!(missed(&done), [("long", Reason::TooLong)]);
    assert!(done.strip.is_none());
}

/// Нечисловой отметки на рисунке нет: место у левого верхнего угла свободно.
#[test]
fn a_marker_without_a_place_is_skipped() {
    let mut field = Field::new(400.0, 300.0);
    field.mark(label("a", 2, point(5.0, 40.0), "ω = 1"));
    let clean = done(&field);
    for (x, y) in [(f64::NAN, f64::NAN), (f64::NAN, 20.0), (20.0, f64::INFINITY)] {
        field.markers.push(Marker { at: point(x, y), radius: 4.0 });
    }
    assert_eq!(clean, field.place());
}
