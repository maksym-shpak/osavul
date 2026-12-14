//! Зіставлення записів двох версій одного простеженого файла: чи продовжує запис дитини
//! історію запису батька, чи створений на цьому ребрі, чи його походження спірне.
//!
//! Працює лише з внутрішніми описами; номери рядків і порядок сусідів не беруть участі.

use crate::function_metrics::{Descriptor, Fragment, Scope};
use std::collections::BTreeMap;

/// Походження запису версії-дитини відносно версії-батька.
#[allow(dead_code)] // Споживач — внески на графі (function_history::trace).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Продовжує запис батька; `changed` — власний текст відрізняється (зміна імені теж).
    Continues { parent: usize, changed: bool },
    /// Запис з'явився на цьому ребрі.
    Created,
    /// Походження не доведено: `ambiguous-match`.
    Ambiguous,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Open,
    Paired(usize),
    Ambiguous,
}

/// Область: найближчий охопний запис (індекс у версії батька) і контейнери між ним і записом.
type Area = (Option<usize>, Vec<Scope>);

fn tail(all: &[Descriptor], i: usize) -> Vec<Scope> {
    let d = &all[i];
    // Власний контекст охопного запису — елемент одразу за його областю.
    let skip = d.parent.map_or(0, |p| all[p].scope.len() + 1);
    d.scope.get(skip..).unwrap_or(&[]).to_vec()
}

/// Глибина вкладення записів; батько завжди має меншу глибину.
fn depths(all: &[Descriptor]) -> Vec<usize> {
    all.iter()
        .map(|d| {
            let mut depth = 0;
            let mut at = d.parent;
            while let Some(p) = at {
                depth += 1;
                at = all[p].parent;
            }
            depth
        })
        .collect()
}

/// Пари, де ключ збігається й трапляється рівно раз з кожного боку.
fn mutual_pairs(
    child: &[Descriptor],
    parent: &[Descriptor],
    cs: &[usize],
    ps: &[usize],
    key: for<'d> fn(&'d Descriptor) -> &'d [Fragment],
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for &c in cs {
        let k = key(&child[c]);
        if cs.iter().filter(|&&o| key(&child[o]) == k).count() != 1 {
            continue;
        }
        let mut hits = ps.iter().filter(|&&p| key(&parent[p]) == k);
        if let (Some(&p), None) = (hits.next(), hits.next()) {
            out.push((c, p));
        }
    }
    out
}

fn text(d: &Descriptor) -> &[Fragment] {
    &d.text
}

fn masked(d: &Descriptor) -> &[Fragment] {
    &d.masked
}

struct Run<'a> {
    child: &'a [Descriptor],
    parent: &'a [Descriptor],
    cstate: Vec<State>,
    pstate: Vec<State>,
}

impl Run<'_> {
    fn pair(&mut self, c: usize, p: usize) {
        self.cstate[c] = State::Paired(p);
        self.pstate[p] = State::Paired(c);
    }

    fn open(&self, cs: &[usize], ps: &[usize]) -> (Vec<usize>, Vec<usize>) {
        (
            cs.iter()
                .copied()
                .filter(|&c| self.cstate[c] == State::Open)
                .collect(),
            ps.iter()
                .copied()
                .filter(|&p| self.pstate[p] == State::Open)
                .collect(),
        )
    }

    fn area(&mut self, cs: &[usize], ps: &[usize]) {
        self.named(cs, ps);
        self.unnamed(cs, ps);
        self.renamed(cs, ps);
    }

    fn named(&mut self, cs: &[usize], ps: &[usize]) {
        type Key<'k> = (&'static str, &'k str);
        let mut keys: BTreeMap<Key<'_>, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
        for &c in cs {
            if let Some(n) = &self.child[c].name {
                keys.entry((self.child[c].kind, n.as_str()))
                    .or_default()
                    .0
                    .push(c);
            }
        }
        for &p in ps {
            if let Some(n) = &self.parent[p].name {
                keys.entry((self.parent[p].kind, n.as_str()))
                    .or_default()
                    .1
                    .push(p);
            }
        }
        let groups: Vec<_> = keys.into_values().collect();
        for (cv, pv) in groups {
            if cv.is_empty() || pv.is_empty() {
                continue;
            }
            if cv.len() == 1 && pv.len() == 1 {
                self.pair(cv[0], pv[0]);
                continue;
            }
            for (c, p) in mutual_pairs(self.child, self.parent, &cv, &pv, text) {
                self.pair(c, p);
            }
            let (rc, rp) = self.open(&cv, &pv);
            if rc.len() == 1 && rp.len() == 1 {
                self.pair(rc[0], rp[0]);
            } else if !rc.is_empty() && !rp.is_empty() {
                for c in rc {
                    self.cstate[c] = State::Ambiguous;
                }
                for p in rp {
                    self.pstate[p] = State::Ambiguous;
                }
            }
        }
    }

    fn unnamed(&mut self, cs: &[usize], ps: &[usize]) {
        let mut kinds: Vec<&'static str> = cs
            .iter()
            .filter(|&&c| self.child[c].name.is_none())
            .map(|&c| self.child[c].kind)
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        for kind in kinds {
            let pick = |all: &[Descriptor], v: &[usize]| -> Vec<usize> {
                v.iter()
                    .copied()
                    .filter(|&i| all[i].name.is_none() && all[i].kind == kind)
                    .collect()
            };
            let (uc, up) = (pick(self.child, cs), pick(self.parent, ps));
            let (uc, up) = self.open(&uc, &up);
            for (c, p) in mutual_pairs(self.child, self.parent, &uc, &up, text) {
                self.pair(c, p);
            }
        }
    }

    /// Чисте перейменування: серед непарних записів того самого виду збігається маскований текст.
    fn renamed(&mut self, cs: &[usize], ps: &[usize]) {
        let (oc, op) = self.open(cs, ps);
        let named = |all: &[Descriptor], v: &[usize], kind: &str| -> Vec<usize> {
            v.iter()
                .copied()
                .filter(|&i| {
                    all[i].kind == kind
                        && all[i].name.is_some()
                        && all[i].masked.contains(&Fragment::Name)
                })
                .collect()
        };
        let mut kinds: Vec<&'static str> = oc.iter().map(|&c| self.child[c].kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        for kind in kinds {
            let (kc, kp) = (named(self.child, &oc, kind), named(self.parent, &op, kind));
            for (c, p) in mutual_pairs(self.child, self.parent, &kc, &kp, masked) {
                self.pair(c, p);
            }
        }
    }
}

/// Зіставляє записи версії-дитини з записами версії-батька.
///
/// Області розглядаються від зовнішніх до внутрішніх: вкладені записи зіставляються лише
/// всередині вже парного охопного запису. Залишки оцінюються в межах усього файла: самі нові
/// записи — створення, нові разом зі зниклими — спірне походження.
#[allow(dead_code)] // Споживач — внески на графі (function_history::trace).
pub fn match_versions(child: &[Descriptor], parent: &[Descriptor]) -> Vec<Origin> {
    let mut groups: BTreeMap<Area, Vec<usize>> = BTreeMap::new();
    for i in 0..parent.len() {
        groups
            .entry((parent[i].parent, tail(parent, i)))
            .or_default()
            .push(i);
    }
    let mut run = Run {
        child,
        parent,
        cstate: vec![State::Open; child.len()],
        pstate: vec![State::Open; parent.len()],
    };
    let depth = depths(child);
    let top = depth.iter().copied().max().unwrap_or(0);
    for level in 0..=top {
        let mut here: BTreeMap<Area, Vec<usize>> = BTreeMap::new();
        for i in (0..child.len()).filter(|&i| depth[i] == level) {
            let anchor = match child[i].parent {
                None => None,
                Some(p) => match run.cstate[p] {
                    State::Paired(q) => Some(q),
                    State::Ambiguous => {
                        run.cstate[i] = State::Ambiguous;
                        continue;
                    }
                    // Охопний запис новий: вкладені нові разом із ним.
                    State::Open => continue,
                },
            };
            here.entry((anchor, tail(child, i))).or_default().push(i);
        }
        for (area, cs) in here {
            let ps = groups.get(&area).map_or(&[][..], Vec::as_slice);
            run.area(&cs, ps);
        }
    }
    // Спірна область батька поширюється на його вкладені записи.
    let mut order: Vec<usize> = (0..parent.len()).collect();
    let pdepth = depths(parent);
    order.sort_by_key(|&i| pdepth[i]);
    for i in order {
        if let Some(p) = parent[i].parent
            && run.pstate[i] == State::Open
            && run.pstate[p] == State::Ambiguous
        {
            run.pstate[i] = State::Ambiguous;
        }
    }
    let vanished = run.pstate.contains(&State::Open);
    run.cstate
        .iter()
        .enumerate()
        .map(|(i, state)| match *state {
            State::Paired(p) => Origin::Continues {
                parent: p,
                changed: child[i].text != parent[p].text,
            },
            State::Ambiguous => Origin::Ambiguous,
            State::Open if vanished => Origin::Ambiguous,
            State::Open => Origin::Created,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::functions_report::describe;

    fn versions(path: &str, child: &str, parent: &str) -> (Vec<Descriptor>, Vec<Origin>) {
        let c = describe(path.as_bytes(), child.as_bytes()).unwrap();
        let p = describe(path.as_bytes(), parent.as_bytes()).unwrap();
        let origins = match_versions(&c, &p);
        (c, origins)
    }

    fn name(d: &Descriptor) -> String {
        d.name.clone().unwrap_or_default()
    }

    /// `ім'я -> (changed | created | ambiguous)` у порядку записів дитини.
    fn summary(path: &str, child: &str, parent: &str) -> Vec<String> {
        let (c, o) = versions(path, child, parent);
        c.iter()
            .zip(o)
            .map(|(d, o)| {
                let tag = match o {
                    Origin::Continues { changed: true, .. } => "changed",
                    Origin::Continues { .. } => "same",
                    Origin::Created => "created",
                    Origin::Ambiguous => "ambiguous",
                };
                format!("{}:{tag}", name(d))
            })
            .collect()
    }

    #[test]
    fn unique_key_continues_and_only_own_text_counts() {
        let parent = "fn a() { 1 }\nfn b() { 2 }\n";
        let child = "// нові рядки\n\nfn a() { 10 }\nfn b() { 2 }\n";
        assert_eq!(summary("a.rs", child, parent), ["a:changed", "b:same"]);
        let shifted = "\n\n\nfn a() { 1 }\nfn b() { 2 }\n";
        assert_eq!(summary("a.rs", shifted, parent), ["a:same", "b:same"]);
        let ts = "function a() { return 1; }\nfunction b() {}\n";
        let ts_new = "\n\nfunction a() { return 1; }\nfunction b() { }\n";
        assert_eq!(summary("a.ts", ts_new, ts), ["a:same", "b:changed"]);
    }

    #[test]
    fn same_method_in_different_owners_keeps_its_own_history() {
        let parent = "impl A { fn m() { 1 } }\nimpl B { fn m() { 1 } }\n";
        let child = "impl A { fn m() { 1 } }\nimpl B { fn m() { 2 } }\n";
        let (c, o) = versions("a.rs", child, parent);
        assert_eq!(
            o,
            [
                Origin::Continues {
                    parent: 0,
                    changed: false
                },
                Origin::Continues {
                    parent: 1,
                    changed: true
                }
            ]
        );
        assert_eq!(c.len(), 2);
        let ts_parent = "class A { m() { 1 } }\nclass B { m() { 1 } }\n";
        let ts_child = "class B { m() { 1 } }\nclass A { m() { 2 } }\n";
        assert_eq!(
            summary("a.ts", ts_child, ts_parent),
            ["m:same", "m:changed"]
        );
    }

    #[test]
    fn repeated_key_uses_unique_exact_pairs_then_the_last_remainder() {
        // Два однойменні в одній області: збіг тексту розв'язує, залишок — пара.
        let dup_parent = "fn m() { 1 }\nfn m() { 2 }\n";
        let dup_child = "fn m() { 2 }\nfn m() { 3 }\n";
        assert_eq!(
            summary("a.rs", dup_child, dup_parent),
            ["m:same", "m:changed"]
        );
        // Нічого точного: колізія.
        let none = "fn m() { 4 }\nfn m() { 5 }\n";
        assert_eq!(
            summary("a.rs", none, dup_parent),
            ["m:ambiguous", "m:ambiguous"]
        );
        // Колізія не залежить від номерів рядків.
        let moved = "\n\n\nfn m() { 4 }\n\nfn m() { 5 }\n";
        assert_eq!(
            summary("a.rs", moved, dup_parent),
            ["m:ambiguous", "m:ambiguous"]
        );
    }

    #[test]
    fn pure_rename_counts_and_reordering_does_not() {
        let parent = "fn a() { work() }\nfn b() { other() }\n";
        let renamed = "fn c() { work() }\nfn b() { other() }\n";
        assert_eq!(summary("a.rs", renamed, parent), ["c:changed", "b:same"]);
        let swapped = "fn b() { other() }\nfn a() { work() }\n";
        assert_eq!(summary("a.rs", swapped, parent), ["b:same", "a:same"]);
        // Перейменування з переписуванням: спірне, сусід зберігає результат.
        let rewritten = "fn c() { work(1) }\nfn b() { other() }\n";
        assert_eq!(
            summary("a.rs", rewritten, parent),
            ["c:ambiguous", "b:same"]
        );
        // Перейменування не має бути однозначним — тоді й пари немає.
        let twins_parent = "fn a() { w() }\nfn b() { w() }\n";
        let twins_child = "fn c() { w() }\nfn d() { w() }\n";
        assert_eq!(
            summary("a.rs", twins_child, twins_parent),
            ["c:ambiguous", "d:ambiguous"]
        );
    }

    #[test]
    fn nested_records_follow_a_renamed_owner() {
        let parent = "fn outer() {\n    fn inner() { 1 }\n    inner()\n}\n";
        let child = "fn renamed() {\n    fn inner() { 2 }\n    inner()\n}\n";
        assert_eq!(
            summary("a.rs", child, parent),
            ["renamed:changed", "inner:changed"]
        );
        let same_inner = child.replace("{ 2 }", "{ 1 }");
        assert_eq!(
            summary("a.rs", &same_inner, parent),
            ["renamed:changed", "inner:same"]
        );
        // Вкладений запис у спірному власнику спірний.
        let ts_parent = "function o() { function i() {} }\nfunction k() {}\n";
        let ts_child = "function p() { function i() {} v(); }\nfunction k() {}\n";
        assert_eq!(
            summary("a.ts", ts_child, ts_parent),
            ["p:ambiguous", "i:ambiguous", "k:same"]
        );
    }

    #[test]
    fn creation_split_and_merge() {
        let parent = "fn keep() { 1 }\n";
        // Лише нові залишки — створення, сусід редагується.
        let added = "fn keep() { 2 }\nfn fresh() { 3 }\n";
        assert_eq!(
            summary("a.rs", added, parent),
            ["keep:changed", "fresh:created"]
        );
        // Файл без записів.
        assert_eq!(
            summary("a.rs", "fn n() {}\n", "const X: u8 = 1;\n"),
            ["n:created"]
        );
        // Поділ зі збереженим ключем.
        let split_parent = "fn big() { a(); b(); }\n";
        let split = "fn big() { a(); }\nfn part() { b(); }\n";
        assert_eq!(
            summary("a.rs", split, split_parent),
            ["big:changed", "part:created"]
        );
        // Об'єднання зі збереженим ключем: зникла функція не заважає.
        let merged_parent = "fn big() { a(); }\nfn gone() { b(); }\n";
        let merged = "fn big() { a(); b(); }\n";
        assert_eq!(summary("a.rs", merged, merged_parent), ["big:changed"]);
        // Поділ без збереженого ключа: зникла й нові — спірне.
        let lost = "fn x() { a(); }\nfn y() { b(); }\n";
        assert_eq!(
            summary("a.rs", lost, "fn big() { a(); b(); }\n"),
            ["x:ambiguous", "y:ambiguous"]
        );
    }

    #[test]
    fn moving_between_areas_without_proof_is_ambiguous() {
        let parent = "mod a { fn f() { 1 } }\nmod b { }\n";
        let child = "mod a { }\nmod b { fn f() { 1 } }\n";
        assert_eq!(summary("a.rs", child, parent), ["f:ambiguous"]);
    }

    #[test]
    fn unnamed_records_need_a_unique_text_match() {
        let parent = "export default function () { return 1; }\n";
        assert_eq!(summary("a.ts", parent, parent), [":same"]);
        let edited = "export default function () { return 2; }\n";
        assert_eq!(summary("a.ts", edited, parent), [":ambiguous"]);
    }
}
