//! Спільне представлення пофункційного звіту: координати редактора й облік внесків власників.

use crate::rust_source::line_starts;
use crate::ts_source::line_of;
use serde::Serialize;
use std::collections::HashMap;

/// Позиція в тексті: рядок і колонка від 1; колонка — в одиницях UTF-16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

/// Межі тіла: `to` стоїть одразу після останнього символа.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Body {
    pub from: Pos,
    pub to: Pos,
}

/// Внесок у дві метрики: власник запису або `outside`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Totals {
    pub cyclomatic: u64,
    pub cognitive: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub name: Option<String>,
    pub name_at: Pos,
    pub start: Pos,
    pub body: Body,
    pub nesting: u32,
    pub lines: u32,
    pub params: u32,
    /// Прямий `#[test]` самої функції або прямий `#[cfg(test)]` її написаної області.
    pub test: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionRecord {
    pub draft: Draft,
    pub cyclomatic: u64,
    pub cognitive: u64,
}

/// Вид синтаксичного власника в ключі області.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScopeKind {
    Module,
    Trait,
    Impl,
    Function,
    /// Іменований елемент-значення Rust (`const`, `static`): вид і ім'я.
    Item,
    /// Клас TypeScript з написаним іменем.
    Class,
    /// Об'єкт, прив'язаний до імені.
    Object,
    /// Безіменний контейнер чи запис: ім'я області — синтаксична роль і токени заголовка.
    Anonymous,
    /// Безіменний клас-значення.
    AnonymousClass,
    /// Безіменний об'єктний літерал.
    AnonymousObject,
    /// Гілка `if` чи `else` Rust: роль і токени умови; однакові ключі — колізія екземплярів.
    Branch,
}

impl ScopeKind {
    pub fn is_anonymous(self) -> bool {
        matches!(
            self,
            Self::Anonymous | Self::AnonymousClass | Self::AnonymousObject | Self::Branch
        )
    }
}

/// Один рівень власників запису: вид і написане ім'я або токени заголовка.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Scope {
    pub kind: ScopeKind,
    pub name: String,
}

/// Частина порівнюваного власного тексту. `Nested` заміщує пряме вкладене оголошення з власним
/// записом, `Name` — ім'я чи прив'язку у вигляді для маскування.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fragment {
    Text(String),
    Nested,
    Name,
}

/// Внутрішній опис запису в одній версії файла. Публічні координати його не адресують: опис
/// стосується лише власної ревізії, а `parent` — індекс у тому самому відсортованому списку.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Descriptor {
    pub scope: Vec<Scope>,
    /// Ідентифікатор екземпляра кожного власника зі `scope` (порожньо, якщо не відомий). Для
    /// безіменних контейнерів з однаковим ключем відрізняє екземпляри в межах версії.
    pub owners: Vec<usize>,
    pub kind: &'static str,
    pub name: Option<String>,
    pub parent: Option<usize>,
    /// Власний текст зі справжнім іменем.
    pub text: Vec<Fragment>,
    /// Той самий текст, де ім'я чи прив'язку замінено на `Name`.
    pub masked: Vec<Fragment>,
}

/// Запис разом з описом, пов'язані до сортування.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Described {
    pub record: FunctionRecord,
    pub descriptor: Descriptor,
}

/// Байтові межі власного оголошення, його імені та прямих вкладених записів у тексті `source`.
pub struct Extent<'a> {
    pub source: &'a str,
    pub decl: (usize, usize),
    pub name: Option<(usize, usize)>,
    pub nested: Vec<(usize, usize)>,
}

impl Extent<'_> {
    /// Фрагменти тексту: справжній і з маскованим ім'ям. Вкладені межі мають лежати в `decl`.
    pub fn fragments(&self) -> (Vec<Fragment>, Vec<Fragment>) {
        let mut cuts: Vec<(usize, usize, bool)> =
            self.nested.iter().map(|&(a, b)| (a, b, true)).collect();
        cuts.sort();
        let (start, end) = self.decl;
        let mut plain = Vec::new();
        let mut masked = Vec::new();
        let mut at = start;
        let mut push = |from: usize, to: usize, nested: bool| {
            if nested {
                plain.push(Fragment::Nested);
                masked.push(Fragment::Nested);
                return;
            }
            if from >= to {
                return;
            }
            plain.push(Fragment::Text(self.source[from..to].to_string()));
            match self.name.filter(|&(a, b)| from <= a && b <= to) {
                Some((a, b)) => {
                    for (x, y, mark) in [(from, a, false), (a, b, true), (b, to, false)] {
                        if mark {
                            masked.push(Fragment::Name);
                        } else if x < y {
                            masked.push(Fragment::Text(self.source[x..y].to_string()));
                        }
                    }
                }
                None => masked.push(Fragment::Text(self.source[from..to].to_string())),
            }
        };
        for (a, b, _) in cuts {
            if a < at {
                continue;
            }
            push(at, a, false);
            push(a, b, true);
            at = b;
        }
        push(at, end, false);
        (plain, masked)
    }
}

/// Карта LF-рядків тексту для перетворення байтових зсувів у координати редактора.
pub struct LineMap<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> LineMap<'a> {
    /// `text` — підготовлений текст, до якого відносяться зсуви. Початковий BOM, якщо він є,
    /// колонок не додає. Рядки розділяє лише LF.
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            starts: line_starts(text),
        }
    }

    /// Позиція байтового зсуву; зсув має лежати на межі символа.
    pub fn pos(&self, offset: usize) -> Pos {
        let index = line_of(&self.starts, offset);
        let mut slice = &self.text[self.starts[index]..offset];
        if index == 0 {
            slice = slice.strip_prefix('\u{feff}').unwrap_or(slice);
        }
        // CR безпосередньо перед LF належить закінченню рядка й ширини не має.
        if slice.ends_with('\r') && self.text[offset..].starts_with('\n') {
            slice = &slice[..slice.len() - 1];
        }
        let units: usize = slice.chars().map(char::len_utf16).sum();
        Pos {
            line: index as u32 + 1,
            col: units as u32 + 1,
        }
    }

    pub fn body(&self, from: usize, to: usize) -> Body {
        Body {
            from: self.pos(from),
            to: self.pos(to),
        }
    }

    /// Кількість фізичних рядків від першого до рядка останнього включеного символу.
    pub fn lines(&self, from: usize, to: usize) -> u32 {
        let first = line_of(&self.starts, from);
        let last = if to > from {
            line_of(&self.starts, to - 1)
        } else {
            first
        };
        (last - first) as u32 + 1
    }
}

/// Облік внесків: індекси записів видають до розподілу, сортування — лише після нього.
#[derive(Default)]
pub struct Ledger {
    drafts: Vec<Draft>,
    totals: Vec<Totals>,
    descriptors: Vec<Option<Descriptor>>,
    outside: Totals,
}

impl Ledger {
    pub fn register(&mut self, draft: Draft) -> usize {
        self.drafts.push(draft);
        self.totals.push(Totals::default());
        self.descriptors.push(None);
        self.drafts.len() - 1
    }

    /// Реєструє запис разом з описом; `Descriptor::parent` — індекс, виданий цим самим обліком.
    pub fn register_described(&mut self, draft: Draft, descriptor: Descriptor) -> usize {
        let index = self.register(draft);
        self.descriptors[index] = Some(descriptor);
        index
    }

    pub fn add(&mut self, owner: Option<usize>, cyclomatic: u64, cognitive: u64) {
        let t = match owner {
            Some(i) => &mut self.totals[i],
            None => &mut self.outside,
        };
        t.cyclomatic += cyclomatic;
        t.cognitive += cognitive;
    }

    pub fn finish(self) -> (Vec<FunctionRecord>, Totals) {
        let mut records = self.records();
        records.sort_by_key(|r| (r.draft.name_at, r.draft.start, r.draft.body.from));
        (records, self.outside)
    }

    /// Сортує так само, як `finish`; описи йдуть за своїми записами, а `parent` вказує на
    /// індекс у відсортованому списку. Усі записи мають бути зареєстровані з описом.
    pub fn finish_described(mut self) -> (Vec<Described>, Totals) {
        let descriptors = std::mem::take(&mut self.descriptors);
        let records = self.records();
        let mut order: Vec<usize> = (0..records.len()).collect();
        order.sort_by_key(|&i| {
            let d = &records[i].draft;
            (d.name_at, d.start, d.body.from)
        });
        let mut position = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            position[old] = new;
        }
        let mut slots: Vec<_> = records.into_iter().zip(descriptors).map(Some).collect();
        let described = order
            .iter()
            .map(|&old| {
                let (record, descriptor) =
                    slots[old].take().expect("кожен запис береться один раз");
                let mut descriptor = descriptor.expect("запис зареєстровано з описом");
                descriptor.parent = descriptor.parent.map(|p| position[p]);
                Described { record, descriptor }
            })
            .collect();
        (described, self.outside)
    }

    fn records(&self) -> Vec<FunctionRecord> {
        self.drafts
            .iter()
            .cloned()
            .zip(&self.totals)
            .map(|(draft, t)| FunctionRecord {
                draft,
                cyclomatic: t.cyclomatic,
                cognitive: t.cognitive,
            })
            .collect()
    }
}

/// Межі вузла функції (`start`, `end`) → індекс її запису в `Ledger`.
pub type Nodes = HashMap<(u32, u32), usize>;

/// Спрямовує прирости лічильника поточному власнику: найближчому запису або `outside`.
pub struct Attribution<'l> {
    ledger: &'l mut Ledger,
    nodes: &'l Nodes,
    current: Option<usize>,
}

impl<'l> Attribution<'l> {
    pub fn new(ledger: &'l mut Ledger, nodes: &'l Nodes) -> Self {
        Self {
            ledger,
            nodes,
            current: None,
        }
    }

    /// Вхід у вузол: якщо він має запис, той стає власником. Повертає попереднього власника
    /// для `leave`; вузол без запису власника успадковує.
    pub fn enter(&mut self, key: (u32, u32)) -> Option<usize> {
        let previous = self.current;
        if let Some(&index) = self.nodes.get(&key) {
            self.current = Some(index);
        }
        previous
    }

    pub fn leave(&mut self, previous: Option<usize>) {
        self.current = previous;
    }

    pub fn add(&mut self, cyclomatic: u64, cognitive: u64) {
        self.ledger.add(self.current, cyclomatic, cognitive);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: u32, col: u32) -> Pos {
        Pos { line, col }
    }

    #[test]
    fn columns_follow_lf_lines_and_utf16() {
        let text = "\u{feff}ab\r\n\u{1F600}x\rq\u{2028}y\u{2029}z\nend";
        let map = LineMap::new(text);
        let at = |needle: &str| map.pos(text.find(needle).unwrap());
        assert_eq!(map.pos(0), p(1, 1));
        assert_eq!(at("a"), p(1, 1));
        assert_eq!(at("b"), p(1, 2));
        // Позиція кінця рядка: CR перед LF ширини не має.
        assert_eq!(map.pos(text.find('\n').unwrap()), p(1, 3));
        assert_eq!(at("\u{1F600}"), p(2, 1));
        assert_eq!(at("x"), p(2, 3));
        // Одинокий CR, U+2028 і U+2029 рядок не розділяють.
        assert_eq!(at("q"), p(2, 5));
        assert_eq!(at("y"), p(2, 7));
        assert_eq!(at("z"), p(2, 9));
        assert_eq!(at("end"), p(3, 1));
        assert_eq!(map.pos(text.len()), p(3, 4));
    }

    #[test]
    fn body_end_is_exclusive_and_lines_count_last_included_char() {
        let text = "fn f() {}\nfn g() {\n  1\n}\n";
        let map = LineMap::new(text);
        let (a, b) = (text.find('{').unwrap(), text.find("}\n").unwrap() + 1);
        assert_eq!(
            map.body(a, b),
            Body {
                from: p(1, 8),
                to: p(1, 10)
            }
        );
        assert_eq!(map.lines(a, b), 1);
        let (c, d) = (text.rfind('{').unwrap(), text.rfind('}').unwrap() + 1);
        assert_eq!(
            map.body(c, d),
            Body {
                from: p(2, 8),
                to: p(4, 2)
            }
        );
        assert_eq!(map.lines(c, d), 3);
    }

    #[test]
    fn sorting_keeps_totals_with_their_functions() {
        let draft = |name: &str, at: Pos, start: Pos, from: Pos| Draft {
            name: Some(name.into()),
            name_at: at,
            start,
            body: Body { from, to: from },
            nesting: 0,
            lines: 1,
            params: 0,
            test: name == "b" || name == "late",
        };
        let mut ledger = Ledger::default();
        let late = ledger.register(draft("late", p(5, 1), p(5, 1), p(5, 9)));
        let tie_b = ledger.register(draft("b", p(2, 4), p(2, 3), p(2, 9)));
        let tie_a = ledger.register(draft("a", p(2, 4), p(2, 1), p(2, 9)));
        let tie_c = ledger.register(draft("c", p(2, 4), p(2, 3), p(2, 7)));
        ledger.add(Some(late), 1, 10);
        ledger.add(Some(tie_b), 2, 20);
        ledger.add(Some(tie_a), 3, 30);
        ledger.add(Some(tie_c), 4, 40);
        ledger.add(Some(late), 1, 0);
        ledger.add(None, 7, 8);
        let (records, outside) = ledger.finish();
        let got: Vec<_> = records
            .iter()
            .map(|r| {
                (
                    r.draft.name.as_deref().unwrap(),
                    r.cyclomatic,
                    r.cognitive,
                    r.draft.test,
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("a", 3, 30, false),
                ("c", 4, 40, false),
                ("b", 2, 20, true),
                ("late", 2, 10, true)
            ]
        );
        assert_eq!(
            outside,
            Totals {
                cyclomatic: 7,
                cognitive: 8
            }
        );
    }

    #[test]
    fn described_sorting_keeps_text_and_remaps_parents() {
        let draft = |name: &str, at: Pos| Draft {
            name: Some(name.into()),
            name_at: at,
            start: at,
            body: Body { from: at, to: at },
            nesting: 0,
            lines: 1,
            params: 0,
            test: false,
        };
        let desc = |name: &str, parent: Option<usize>| Descriptor {
            owners: Vec::new(),
            scope: Vec::new(),
            kind: "fn",
            name: Some(name.into()),
            parent,
            text: vec![Fragment::Text(name.into())],
            masked: vec![Fragment::Name],
        };
        let mut ledger = Ledger::default();
        let late = ledger.register_described(draft("late", p(9, 1)), desc("late", None));
        let child = ledger.register_described(draft("child", p(5, 1)), desc("child", Some(late)));
        ledger.register_described(draft("first", p(1, 1)), desc("first", None));
        ledger.add(Some(child), 1, 7);
        let (got, _) = ledger.finish_described();
        let rows: Vec<_> = got
            .iter()
            .map(|d| {
                (
                    d.descriptor.name.clone().unwrap(),
                    d.record.cognitive,
                    d.descriptor.parent,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("first".to_string(), 0, None),
                ("child".to_string(), 7, Some(2)),
                ("late".to_string(), 0, None)
            ]
        );
    }

    #[test]
    fn fragments_replace_nested_ranges_and_mask_the_name() {
        let src = "fn a() { fn b() {} x }";
        let extent = Extent {
            source: src,
            decl: (0, src.len()),
            name: Some((3, 4)),
            nested: vec![(9, 18)],
        };
        let (plain, masked) = extent.fragments();
        assert_eq!(
            plain,
            [
                Fragment::Text("fn a() { ".into()),
                Fragment::Nested,
                Fragment::Text(" x }".into())
            ]
        );
        assert_eq!(
            masked,
            [
                Fragment::Text("fn ".into()),
                Fragment::Name,
                Fragment::Text("() { ".into()),
                Fragment::Nested,
                Fragment::Text(" x }".into())
            ]
        );
    }
}
