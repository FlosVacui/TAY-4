//! Свойства на случайных кривых.

mod common;

use common::{Field, check, label, point};
use proptest::prelude::*;
use tay4_figure::{Marker, Rect, Side, Strip};

fn walk() -> impl Strategy<Value = Vec<f64>> {
    let step = (-30.0..30.0, -30.0..30.0, 0..40_u8);
    ((0.0..600.0, 0.0..400.0), proptest::collection::vec(step, 2..200)).prop_map(|(from, steps)| {
        let (mut x, mut y) = from;
        let mut out = vec![x, y];
        for (dx, dy, tear) in steps {
            (x, y) = (x + dx, y + dy);
            out.extend(if tear == 0 { [f64::NAN, f64::NAN] } else { [x, y] });
        }
        out
    })
}

const TEXTS: [&str; 6] = [
    "ω = 1,6714",
    "A = 10,185",
    "полюс",
    "не определено",
    "\u{2212}1",
    "за время расчёта не установился",
];

prop_compose! {
    fn mark()(
        // Половина отметок — на сетке из нескольких мест: совпадения и теснота
        x in prop_oneof![-20.0..620.0, (0..6_i32).prop_map(|i| f64::from(i) * 9.0 + 200.0)],
        y in prop_oneof![-20.0..420.0, (0..6_i32).prop_map(|i| f64::from(i) * 9.0 + 150.0)],
        priority in 1..=4_u8,
        (active, selected) in any::<(bool, bool)>(),
        (series, at) in (0..5_u32, 0..5_u32),
        text in 0..TEXTS.len(),
        event in proptest::option::weighted(0.3, 0..4_u8),
        free in prop_oneof![Just(None), Just(Some(Side::Above)), Just(Some(Side::Below))],
        radius in prop_oneof![Just(0.0), Just(2.8), Just(4.0)],
    ) -> tay4_figure::Label {
        let mut own = label("", priority, point(x, y), TEXTS[text]);
        (own.active, own.selected, own.series, own.point) = (active, selected, series, at);
        (own.free, own.radius, own.event) = (free, radius, event.map(|e| e.to_string()));
        own
    }
}

prop_compose! {
    fn fields()(
        (width, height) in (120.0..900.0, 60.0..500.0),
        lines in proptest::collection::vec(walk(), 0..6),
        guides in proptest::collection::vec(walk(), 0..2),
        marks in proptest::collection::vec(mark(), 1..40),
        spots in proptest::collection::vec((0.0..600.0, 0.0..400.0), 0..60),
        busy in proptest::collection::vec((0.0..600.0, 0.0..400.0, 1.0..120.0, 1.0..60.0), 0..3),
        moving in proptest::bool::weighted(0.2),
        strip in prop_oneof![Just(Strip::Off), Just(Strip::Auto), Just(Strip::Fixed { height: 60.0 })],
    ) -> Field {
        let mut field = Field::new(width, height);
        (field.lines, field.guides) = (lines, guides);
        for (i, mut own) in marks.into_iter().enumerate() {
            own.id = format!("m{i:02}");
            field.mark(own);
        }
        field.markers.extend(spots.into_iter().map(|(x, y)| Marker { at: point(x, y), radius: 2.8 }));
        field.busy = busy.into_iter().map(|(x, y, width, height)| Rect { x, y, width, height }).collect();
        (field.moving, field.strip) = (moving, strip);
        field
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Подпись либо стоит по правилам, либо названа невошедшей.
    #[test]
    fn nothing_is_lost_and_nothing_overlaps(field in fields()) {
        let done = field.place();
        check(&field, &done);
        if field.moving {
            let priority = |id: &str| field.labels.iter().find(|l| l.id == id).map(|l| l.priority);
            prop_assert!(done.placed.iter().all(|p| priority(&p.id) <= Some(2)));
        }
        if let (Some(strip), Strip::Auto) = (&done.strip, field.strip) {
            prop_assert!(field.height - strip.height >= 200.0 - 1e-9);
        }
    }

    /// Порядок подписей, линий и маркеров на входе ничего не меняет.
    #[test]
    fn the_order_of_the_input_does_not_matter(field in fields(), shift in 1..40_usize) {
        let mut other = field.clone();
        let turn = |n: usize| shift % n.max(1);
        other.labels.rotate_left(turn(field.labels.len()));
        other.labels.reverse();
        other.markers.rotate_left(turn(field.markers.len()));
        other.lines.reverse();
        other.guides.reverse();
        other.busy.reverse();
        prop_assert_eq!(field.place(), other.place());
    }

    /// Второстепенная подпись обязательной не мешает: без приоритетов 3 и 4
    /// обязательные стоят там же. Событие у них своё: общее обязательная могла
    /// бы уступить.
    #[test]
    fn lesser_labels_never_push_required_ones(mut field in fields()) {
        for own in field.labels.iter_mut().filter(|l| l.priority > 2) {
            own.event = own.event.take().map(|e| format!("{e}, прочие"));
        }
        let of = |field: &Field| {
            let ids: Vec<_> =
                field.labels.iter().filter(|l| l.priority <= 2).map(|l| l.id.clone()).collect();
            let done = field.place();
            done.placed.into_iter().filter(|p| ids.contains(&p.id)).collect::<Vec<_>>()
        };
        let all = of(&field);
        field.labels.retain(|l| l.priority <= 2);
        prop_assert_eq!(all, of(&field));
    }
}
