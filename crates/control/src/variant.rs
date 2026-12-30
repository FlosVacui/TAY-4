//! Вариант: звенья всех типов, буквы A–D, порядок блоков, зерно
//! (`docs/architecture/variant-v3.md`; FR-SCH-007, FR-SCH-008; М-V-005).
//!
//! Чтение и запись файлов — подэтап 5.9. Здесь — модель, в которую помещается
//! всё содержимое файла, и правила, общие для файла и программы. Причины отказа
//! названы так же, как в таблице раздела 7 `variant-v3.md`.

use crate::formula::{Formula, MAX_FORMULA_LEN};
use crate::scheme::{BlockOrder, FORMULA_TYPE, Position};
use crate::snapshot::Snapshot;
use crate::value::{Letter, NumberText, Scalar, Value};

/// Наибольшее число записей звеньев. FR-SCH-020.
pub const MAX_RECORDS: usize = 500;
/// Наибольшее число значений в записи. FR-SCH-007.
pub const MAX_PARAMS: usize = 20;
/// Наибольшая длина названия, знаков. `variant-v3.md`, раздел 11.
pub const MAX_TITLE_LEN: usize = 200;

/// Незнакомое поле файла: имя и текст значения дословно. Программа его не
/// толкует, но обязана вернуть в файл. `variant-v3.md`, раздел 8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownField {
    /// Имя поля.
    pub name: String,
    /// Текст значения JSON, как в файле.
    pub raw: String,
}

/// Отказ модели варианта.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum VariantError {
    /// Название длиннее 200 знаков или с управляющим знаком.
    BadTitle,
    /// Нет ни одной записи.
    NoRecords,
    /// Больше 500 записей.
    TooManyRecords,
    /// Нет такого типа у позиции.
    TypeRange,
    /// Больше 20 параметров или номер параметра больше 19.
    TooManyParams,
    /// Формула длиннее 400 знаков.
    FormulaLong,
    /// Формула не у типа 21.
    FormulaExtra,
    /// У позиции не выбрана ни одна запись.
    NotSelected(Position),
    /// У позиции выбрано несколько записей.
    ManySelected(Position),
}

impl VariantError {
    /// Код причины из таблицы раздела 7 `variant-v3.md`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::BadTitle => "bad_title",
            Self::NoRecords => "no_records",
            Self::TooManyRecords => "too_many_records",
            Self::TypeRange => "record_type_range",
            Self::TooManyParams => "record_too_many_params",
            Self::FormulaLong => "record_formula_long",
            Self::FormulaExtra => "record_formula_extra",
            Self::NotSelected(_) => "not_selected",
            Self::ManySelected(_) => "many_selected",
        }
    }
}

type Result<T> = core::result::Result<T, VariantError>;

/// Запись звена: параметры одной пары «позиция, тип». FR-SCH-007.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    position: Position,
    kind: u8,
    selected: bool,
    params: Vec<Value>,
    formula: String,
    /// Незнакомые поля записи: живут и удаляются вместе с ней.
    pub unknown: Vec<UnknownField>,
}

impl Record {
    /// Запись с проверкой пределов. Хвост пустых значений отбрасывается: в файл
    /// он не пишется. `variant-v3.md`, раздел 3.
    ///
    /// # Errors
    /// [`VariantError::TypeRange`], [`VariantError::TooManyParams`],
    /// [`VariantError::FormulaLong`], [`VariantError::FormulaExtra`].
    pub fn new(
        position: Position,
        kind: u8,
        selected: bool,
        params: Vec<Value>,
        formula: String,
    ) -> Result<Self> {
        if !(1..=position.max_type()).contains(&kind) {
            return Err(VariantError::TypeRange);
        }
        if params.len() > MAX_PARAMS {
            return Err(VariantError::TooManyParams);
        }
        let mut r =
            Self { position, kind, selected, params, formula: String::new(), unknown: Vec::new() };
        r.drop_empty_tail();
        r.set_formula(formula)?;
        Ok(r)
    }

    fn set_formula(&mut self, formula: String) -> Result<()> {
        if self.kind != FORMULA_TYPE && !formula.is_empty() {
            return Err(VariantError::FormulaExtra);
        }
        if formula.chars().count() > MAX_FORMULA_LEN {
            return Err(VariantError::FormulaLong);
        }
        self.formula = formula;
        Ok(())
    }

    fn drop_empty_tail(&mut self) {
        let used = self.params.iter().rposition(|v| !v.is_empty()).map_or(0, |i| i + 1);
        self.params.truncate(used);
    }

    /// Позиция.
    #[must_use]
    pub fn position(&self) -> Position {
        self.position
    }

    /// Номер типа, с единицы.
    #[must_use]
    pub fn kind(&self) -> u8 {
        self.kind
    }

    /// Работает в расчёте?
    #[must_use]
    pub fn is_selected(&self) -> bool {
        self.selected
    }

    /// Значения до последнего непустого, по порядку типа. Их может быть больше,
    /// чем есть у типа: лишние хранятся, но не считаются.
    #[must_use]
    pub fn params(&self) -> &[Value] {
        &self.params
    }

    /// Текст формулы; пусто, если тип не 21.
    #[must_use]
    pub fn formula(&self) -> &str {
        &self.formula
    }
}

/// Значения букв варианта: текст и число. М-V-014.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Letters {
    values: [NumberText; 4],
}

impl Letters {
    /// Значение буквы.
    #[must_use]
    pub fn get(&self, letter: Letter) -> &NumberText {
        let [a, b, c, d] = &self.values;
        match letter {
            Letter::A => a,
            Letter::B => b,
            Letter::C => c,
            Letter::D => d,
        }
    }

    /// Новое значение буквы.
    pub fn set(&mut self, letter: Letter, value: NumberText) {
        let [a, b, c, d] = &mut self.values;
        *match letter {
            Letter::A => a,
            Letter::B => b,
            Letter::C => c,
            Letter::D => d,
        } = value;
    }
}

/// Значения букв для одного расчёта. У сеток A и B свои в каждом узле.
/// М-B-014.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterValues {
    /// A.
    pub a: Scalar,
    /// B.
    pub b: Scalar,
    /// C; подставляется только в сборке «звенья».
    pub c: Scalar,
    /// D; подставляется только в сборке «звенья».
    pub d: Scalar,
}

impl Default for LetterValues {
    fn default() -> Self {
        (&Letters::default()).into()
    }
}

impl From<&Letters> for LetterValues {
    fn from(l: &Letters) -> Self {
        let of = |x| l.get(x).number();
        Self { a: of(Letter::A), b: of(Letter::B), c: of(Letter::C), d: of(Letter::D) }
    }
}

impl LetterValues {
    /// Значение буквы.
    #[must_use]
    pub fn get(&self, letter: Letter) -> Scalar {
        match letter {
            Letter::A => self.a,
            Letter::B => self.b,
            Letter::C => self.c,
            Letter::D => self.d,
        }
    }
}

/// Какие буквы встречаются в выбранных записях. Признаки двухбитные: бит 1 —
/// A (или C), бит 2 — B (или D). М-V-005.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LetterUse {
    /// `LetAB`: A и B во всех позициях.
    pub ab: u8,
    /// `LetABwrhg`: A и B в звеньях W, R, H, G.
    pub ab_links: u8,
    /// `LetCD`: C и D во всех позициях.
    pub cd: u8,
}

impl LetterUse {
    /// `LetABoth` — разность признаков, а не счётчик букв. М-V-005, шаг 5.
    #[must_use]
    pub fn ab_others(&self) -> u8 {
        self.ab - self.ab_links
    }

    fn add(&mut self, letter: Letter, link: bool) {
        match letter {
            Letter::A | Letter::B => {
                let bit = 1 + u8::from(letter == Letter::B);
                self.ab |= bit;
                if link {
                    self.ab_links |= bit;
                }
            }
            Letter::C => self.cd |= 1,
            Letter::D => self.cd |= 2,
        }
    }
}

/// Вариант CONTROL. `variant-v3.md`, раздел 3.
///
/// Инвариант: у каждой из девяти позиций выбрана ровно одна запись.
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    title: String,
    order: Option<BlockOrder>,
    /// Зерно воздействия типа 5; `None` — не задано, считается нулём.
    pub random_seed: Option<u32>,
    /// Значения букв.
    pub letters: Letters,
    records: Vec<Record>,
    /// Снимки: закреплённые варианты. На расчёт не влияют.
    pub snapshots: Vec<Snapshot>,
    /// Незнакомые поля корня файла.
    pub unknown: Vec<UnknownField>,
}

impl Default for Variant {
    /// Вариант по умолчанию: все позиции — тип 1 с пустыми параметрами, кроме
    /// H = 1 и f = 1. FR-SCH-008.
    fn default() -> Self {
        let record = |position| {
            let one = matches!(position, Position::H | Position::InF);
            Record {
                position,
                kind: 1,
                selected: true,
                params: if one { Value::parse("1").into_iter().collect() } else { Vec::new() },
                formula: String::new(),
                unknown: Vec::new(),
            }
        };
        Self {
            title: String::new(),
            order: None,
            random_seed: None,
            letters: Letters::default(),
            records: Position::ALL.map(record).into(),
            snapshots: Vec::new(),
            unknown: Vec::new(),
        }
    }
}

impl Variant {
    /// Вариант из записей; остальные поля — пустые. Повтор пары «позиция, тип»
    /// допустим: такие записи бывают в старых файлах. `variant-v3.md`, раздел 3.
    ///
    /// # Errors
    /// [`VariantError::NoRecords`], [`VariantError::TooManyRecords`],
    /// [`VariantError::NotSelected`], [`VariantError::ManySelected`] — первая
    /// позиция с нарушением в порядке `WRHGNfgvz`.
    pub fn new(records: Vec<Record>) -> Result<Self> {
        if records.is_empty() {
            return Err(VariantError::NoRecords);
        }
        if records.len() > MAX_RECORDS {
            return Err(VariantError::TooManyRecords);
        }
        for p in Position::ALL {
            match records.iter().filter(|r| r.position == p && r.selected).count() {
                0 => return Err(VariantError::NotSelected(p)),
                1 => {}
                _ => return Err(VariantError::ManySelected(p)),
            }
        }
        Ok(Self { records, ..Self::default() })
    }

    /// Название; пусто, если не задано.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Новое название.
    ///
    /// # Errors
    /// [`VariantError::BadTitle`].
    pub fn set_title(&mut self, title: &str) -> Result<()> {
        if title.chars().count() > MAX_TITLE_LEN || title.chars().any(|c| c.is_ascii_control()) {
            return Err(VariantError::BadTitle);
        }
        title.clone_into(&mut self.title);
        Ok(())
    }

    /// Порядок блоков R и N. `None` — в варианте не записан, действует настройка
    /// программы. FR-SCH-004, FR-SCH-005.
    #[must_use]
    pub fn order(&self) -> Option<BlockOrder> {
        self.order
    }

    /// Новый порядок блоков.
    pub fn set_order(&mut self, order: Option<BlockOrder>) {
        self.order = order;
    }

    /// Все записи в порядке файла.
    #[must_use]
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// Запись, которая работает в расчёте.
    #[must_use]
    pub fn selected(&self, position: Position) -> &Record {
        // Инвариант: такая запись есть. Первая запись — ответ, который не
        // понадобится: он нужен, чтобы ядро не паниковало.
        let mut it = self.records.iter();
        it.find(|r| r.position == position && r.selected).unwrap_or(&self.records[0])
    }

    /// Номер записи пары «позиция, тип»: выбранная, а если её нет — первая.
    fn index_of(&self, position: Position, kind: u8) -> Option<usize> {
        let same = |r: &Record| r.position == position && r.kind == kind;
        let mut it = self.records.iter();
        it.position(|r| same(r) && r.selected).or_else(|| self.records.iter().position(same))
    }

    /// Запись пары «позиция, тип»; у повторов — выбранная, иначе первая.
    /// FR-SCH-007.
    #[must_use]
    pub fn record(&self, position: Position, kind: u8) -> Option<&Record> {
        self.index_of(position, kind).map(|i| &self.records[i])
    }

    /// Номер записи пары; недостающая добавляется в конец.
    fn ensure(&mut self, position: Position, kind: u8) -> Result<usize> {
        if let Some(i) = self.index_of(position, kind) {
            return Ok(i);
        }
        let record = Record::new(position, kind, false, Vec::new(), String::new())?;
        if self.records.len() >= MAX_RECORDS {
            return Err(VariantError::TooManyRecords);
        }
        self.records.push(record);
        Ok(self.records.len() - 1)
    }

    /// Выбор типа: отметка снимается с прежней записи и ставится на новую.
    /// Параметры прежнего типа остаются. FR-SCH-007; `variant-v3.md`, раздел 12.
    ///
    /// # Errors
    /// [`VariantError::TypeRange`], [`VariantError::TooManyRecords`]; вариант
    /// тогда не меняется.
    pub fn select(&mut self, position: Position, kind: u8) -> Result<()> {
        let index = self.ensure(position, kind)?;
        for (i, r) in self.records.iter_mut().enumerate() {
            if r.position == position {
                r.selected = i == index;
            }
        }
        Ok(())
    }

    /// Значение параметра `index` (с нуля) у пары «позиция, тип».
    ///
    /// # Errors
    /// [`VariantError::TooManyParams`] и отказы [`Variant::select`].
    pub fn set_param(
        &mut self,
        position: Position,
        kind: u8,
        index: usize,
        value: Value,
    ) -> Result<()> {
        if index >= MAX_PARAMS {
            return Err(VariantError::TooManyParams);
        }
        let i = self.ensure(position, kind)?;
        let r = &mut self.records[i];
        if r.params.len() <= index {
            r.params.resize(index + 1, Value::default());
        }
        r.params[index] = value;
        r.drop_empty_tail();
        Ok(())
    }

    /// Текст формулы звена типа 21. Грамматика не проверяется: неверная формула
    /// — отказ сборки MSG-012.
    ///
    /// # Errors
    /// [`VariantError::FormulaLong`], [`VariantError::TypeRange`] — позиция не
    /// W, R, H, G; [`VariantError::TooManyRecords`].
    pub fn set_formula(&mut self, position: Position, formula: &str) -> Result<()> {
        if formula.chars().count() > MAX_FORMULA_LEN {
            return Err(VariantError::FormulaLong);
        }
        let i = self.ensure(position, FORMULA_TYPE)?;
        self.records[i].set_formula(formula.to_owned())
    }

    /// Лёгкая копия для пробной сборки: выбранные записи и значения букв, а у
    /// позиции `position` параметр `index` заменён на `value`. Сам вариант не
    /// меняется. FR-INP-023.
    ///
    /// Записи невыбранных типов на сборку не влияют и не копируются: в файл
    /// такую копию писать нельзя.
    ///
    /// # Errors
    /// [`VariantError::TooManyParams`].
    pub fn preview(&self, position: Position, index: usize, value: Value) -> Result<Self> {
        let mut copy = Self {
            order: self.order,
            random_seed: self.random_seed,
            letters: self.letters.clone(),
            records: Position::ALL.map(|p| self.selected(p).clone()).into(),
            ..Self::default()
        };
        copy.set_param(position, self.selected(position).kind, index, value)?;
        Ok(copy)
    }

    /// Буквы выбранных записей. У формулы считаются A и B в её тексте.
    /// М-V-005, шаги 1–5; FR-INP-013.
    ///
    /// Просматриваются все значения записи, и лишние для типа тоже, как в 1.1.
    #[must_use]
    pub fn letter_use(&self) -> LetterUse {
        let mut used = LetterUse::default();
        for r in self.records.iter().filter(|r| r.selected) {
            let link = r.position.is_link();
            r.params.iter().filter_map(Value::letter).for_each(|l| used.add(l, link));
            Formula::letters_in(&r.formula).for_each(|l| used.add(l, link));
        }
        used
    }

    /// Метка NL: тип N не равен 1. М-V-005, шаг 6; FR-SCH-021.
    #[must_use]
    pub fn is_nonlinear(&self) -> bool {
        self.selected(Position::N).kind != 1
    }

    /// Метка NG: параметр W, R, H или G начинается со знака «−». Смотрится
    /// текст, а не число: «−0» старого файла метку даёт. М-V-005, шаг 7.
    #[must_use]
    pub fn has_negative(&self) -> bool {
        Position::LINKS
            .into_iter()
            .flat_map(|p| self.selected(p).params())
            .any(|v| v.text().starts_with('-'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(t: &str) -> Value {
        Value::parse(t).unwrap()
    }

    fn with(cells: &[(Position, &str)]) -> Variant {
        let mut v = Variant::default();
        for (i, &(p, t)) in cells.iter().enumerate() {
            v.set_param(p, 1, i, value(t)).unwrap();
        }
        v
    }

    #[test]
    fn default_variant() {
        let v = Variant::default();
        assert_eq!(v.records().len(), 9);
        for (r, p) in v.records().iter().zip(Position::ALL) {
            assert_eq!((r.position(), r.kind(), r.is_selected()), (p, 1, true));
            let one = matches!(p, Position::H | Position::InF);
            let texts: Vec<_> = r.params().iter().map(Value::text).collect();
            assert_eq!(texts, if one { vec!["1"] } else { vec![] });
        }
        assert_eq!((v.title(), v.order(), v.random_seed), ("", None, None));
        assert_eq!(Variant::new(v.records().to_vec()), Ok(v.clone()));
        assert_eq!(LetterValues::default().get(Letter::A), Scalar::ZERO);
        assert!(!v.is_nonlinear() && !v.has_negative());
    }

    #[test]
    fn m_v_005_letter_flags() {
        use Position::{InF, R, W};
        // (LetAB, LetABwrhg, LetCD, LetABoth)
        let cases: [(&[(Position, &str)], _); 6] = [
            (&[(W, "A")], (1, 1, 0, 0)),
            (&[(W, "A"), (InF, "B")], (3, 1, 0, 2)),
            (&[(InF, "C")], (0, 0, 1, 0)),
            (&[(W, "A"), (R, "A")], (1, 1, 0, 0)),
            (&[(W, "A"), (InF, "A")], (1, 1, 0, 0)),
            (&[(W, "A"), (W, "A"), (W, "B")], (3, 3, 0, 0)),
        ];
        for (cells, want) in cases {
            let u = with(cells).letter_use();
            assert_eq!((u.ab, u.ab_links, u.cd, u.ab_others()), want, "{cells:?}");
        }
        let u = with(&[(InF, "C"), (W, "D")]).letter_use();
        assert_eq!((u.ab, u.cd), (0, 3));
        // Невыбранная запись не участвует, буквы формулы — да.
        let mut v = with(&[(W, "A")]);
        v.set_formula(W, "exp(-B*p)/(p+1)").unwrap();
        assert_eq!(v.letter_use().ab, 1);
        v.select(W, 21).unwrap();
        let u = v.letter_use();
        assert_eq!((u.ab, u.ab_links), (2, 2));
    }

    #[test]
    fn m_v_005_marks() {
        use Position::{G, InF, N, W};
        assert!(with(&[(G, "-0.5")]).has_negative());
        assert!(with(&[(W, "-0")]).has_negative());
        assert!(!with(&[(InF, "-1"), (N, "-1"), (W, "1e-5")]).has_negative());
        let mut v = Variant::default();
        v.select(N, 7).unwrap();
        assert!(v.is_nonlinear());
    }

    #[test]
    fn types_keep_their_own_params() {
        use Position::R;
        let mut v = Variant::default();
        v.set_param(R, 3, 1, value("2.5")).unwrap();
        assert_eq!(v.selected(R).kind(), 1);
        v.select(R, 3).unwrap();
        v.select(R, 2).unwrap();
        v.set_param(R, 2, 0, value("7")).unwrap();
        v.select(R, 3).unwrap();
        assert_eq!(v.selected(R).params(), [Value::default(), value("2.5")]);
        assert_eq!(v.record(R, 2).unwrap().params(), [value("7")]);
        assert_eq!(v.record(R, 5), None);
        assert_eq!(v.records().iter().filter(|r| r.position() == R).count(), 3);
        assert_eq!(v.records().iter().filter(|r| r.is_selected()).count(), 9);
        // Стёртое последнее значение в записи не остаётся.
        v.set_param(R, 3, 1, Value::default()).unwrap();
        assert!(v.selected(R).params().is_empty());
        // Отказ ничего не меняет.
        let before = v.clone();
        assert_eq!(v.select(R, 22), Err(VariantError::TypeRange));
        assert_eq!(v.select(R, 0), Err(VariantError::TypeRange));
        assert_eq!(v.set_param(R, 3, 20, value("1")), Err(VariantError::TooManyParams));
        assert_eq!(v.set_formula(Position::N, "p"), Err(VariantError::TypeRange));
        assert_eq!(v.set_formula(R, &"p".repeat(401)), Err(VariantError::FormulaLong));
        assert_eq!(v, before);
        assert!(v.set_param(R, 3, 19, value("1")).is_ok());
        assert!(v.set_formula(R, &"p".repeat(400)).is_ok());
        assert_eq!(v.record(R, 21).unwrap().formula().len(), 400);
    }

    #[test]
    fn duplicates_selected_then_first() {
        let rec =
            |sel, t: &str| Record::new(Position::W, 3, sel, vec![value(t)], String::new()).unwrap();
        let mut records = Variant::default().records()[1..].to_vec();
        records.extend([rec(false, "1"), rec(false, "2"), rec(true, "3")]);
        let mut v = Variant::new(records).unwrap();
        assert_eq!(v.record(Position::W, 3).unwrap().params(), [value("3")]);
        v.select(Position::W, 1).unwrap();
        assert_eq!(v.record(Position::W, 3).unwrap().params(), [value("1")]);
        v.select(Position::W, 3).unwrap();
        assert_eq!(v.selected(Position::W).params(), [value("1")]);
        assert_eq!(v.records().iter().filter(|r| r.is_selected()).count(), 9);
    }

    #[test]
    fn refusals_have_file_codes() {
        let all = Variant::default().records().to_vec();
        assert_eq!(Variant::new(vec![]), Err(VariantError::NoRecords));
        assert_eq!(Variant::new(all[1..].to_vec()), Err(VariantError::NotSelected(Position::W)));
        let mut twice = all.clone();
        twice.push(all[4].clone());
        assert_eq!(Variant::new(twice), Err(VariantError::ManySelected(Position::N)));
        let spare = Record::new(Position::W, 2, false, vec![], String::new()).unwrap();
        let fill = |n: usize| {
            let mut r = all.clone();
            r.resize(n, spare.clone());
            Variant::new(r)
        };
        assert_eq!(fill(501), Err(VariantError::TooManyRecords));
        let mut full = fill(500).unwrap();
        assert_eq!(full.select(Position::W, 3), Err(VariantError::TooManyRecords));
        assert!(full.select(Position::W, 2).is_ok());

        let new = |p, kind, n, f: &str| {
            Record::new(p, kind, true, vec![value("1"); n], f.to_owned()).map(|_| ())
        };
        assert_eq!(new(Position::W, 1, 20, ""), Ok(()));
        assert_eq!(new(Position::W, 1, 21, ""), Err(VariantError::TooManyParams));
        assert_eq!(new(Position::W, 1, 0, "p"), Err(VariantError::FormulaExtra));
        assert_eq!(new(Position::W, 21, 0, "p"), Ok(()));
        assert_eq!(new(Position::InF, 11, 0, ""), Err(VariantError::TypeRange));

        let mut v = Variant::default();
        assert_eq!(v.set_title(&"я".repeat(200)), Ok(()));
        for bad in ["я".repeat(201), "a\nb".into(), "\u{7f}".into()] {
            assert_eq!(v.set_title(&bad), Err(VariantError::BadTitle));
        }
        assert_eq!(v.title().chars().count(), 200);
        let codes = [
            (VariantError::BadTitle, "bad_title"),
            (VariantError::NoRecords, "no_records"),
            (VariantError::TooManyRecords, "too_many_records"),
            (VariantError::TypeRange, "record_type_range"),
            (VariantError::TooManyParams, "record_too_many_params"),
            (VariantError::FormulaLong, "record_formula_long"),
            (VariantError::FormulaExtra, "record_formula_extra"),
            (VariantError::NotSelected(Position::W), "not_selected"),
            (VariantError::ManySelected(Position::W), "many_selected"),
        ];
        for (e, code) in codes {
            assert_eq!(e.code(), code);
        }
    }

    #[test]
    fn letters_and_order() {
        let mut v = Variant::default();
        for (i, l) in Letter::ALL.into_iter().enumerate() {
            v.letters.set(l, NumberText::entry(&format!("{}.5", i + 1)).unwrap());
        }
        let x = LetterValues::from(&v.letters);
        for (i, l) in Letter::ALL.into_iter().enumerate() {
            assert_eq!(x.get(l).value(), i as f64 + 1.5);
            assert_eq!(v.letters.get(l).number(), x.get(l));
        }
        v.set_order(Some(BlockOrder::NR));
        assert_eq!(v.order(), Some(BlockOrder::NR));
    }
}
