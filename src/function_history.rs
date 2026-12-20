//! Зіставлення записів двох версій одного простеженого файла: чи продовжує запис дитини
//! історію запису батька, чи створений на цьому ребрі, чи його походження спірне.
//!
//! Працює лише з внутрішніми описами; номери рядків і порядок сусідів не беруть участі.

use crate::function_metrics::{Descriptor, Fragment, Scope};
use crate::ts_functions::HEAD_FINE;
use std::collections::BTreeSet;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Продовжує запис батька; `changed` — власний текст відрізняється (зміна імені теж).
    Continues {
        parent: usize,
        changed: bool,
    },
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

fn tail_owners(all: &[Descriptor], i: usize) -> Vec<usize> {
    let d = &all[i];
    let skip = d.parent.map_or(0, |p| all[p].scope.len() + 1);
    (skip..d.scope.len())
        .filter(|&j| d.scope[j].kind.is_anonymous())
        .filter_map(|j| d.owners.get(j).copied())
        .collect()
}

/// Чи містить область кілька екземплярів з одним ключем з того чи іншого боку. Порядок сусідів і
/// рядки їх не розрізняють, тому такі області не зіставляються.
fn crowded(child: &[Descriptor], parent: &[Descriptor], cs: &[usize], ps: &[usize]) -> bool {
    if cs.is_empty() || ps.is_empty() {
        return false;
    }
    let seen = |all: &[Descriptor], v: &[usize]| -> usize {
        v.iter()
            .map(|&i| tail_owners(all, i))
            .collect::<BTreeSet<_>>()
            .len()
    };
    seen(child, cs) > 1 || seen(parent, ps) > 1
}

/// Область без точної частини ключів заголовків циклів; `None`, якщо таких ключів немає.
fn coarse_tail(all: &[Descriptor], i: usize) -> Option<Vec<Scope>> {
    let t = tail(all, i);
    if !t.iter().any(|s| s.name.contains(HEAD_FINE)) {
        return None;
    }
    Some(
        t.into_iter()
            .map(|mut s| {
                if let Some((coarse, _)) = s.name.split_once(HEAD_FINE) {
                    s.name = coarse.to_string();
                }
                s
            })
            .collect(),
    )
}

fn tail(all: &[Descriptor], i: usize) -> Vec<Scope> {
    let d = &all[i];
    // Власний контекст охопного запису — елемент одразу за його областю.
    let skip = d.parent.map_or(0, |p| all[p].scope.len() + 1);
    d.scope.get(skip..).unwrap_or(&[]).to_vec()
}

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

/// Області розглядаються від зовнішніх до внутрішніх: вкладені записи зіставляються лише
/// всередині вже парного охопного запису. Залишки оцінюються в межах усього файла: самі нові
/// записи — створення, нові разом зі зниклими — спірне походження.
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
            if crowded(child, parent, &cs, ps) {
                for &c in &cs {
                    run.cstate[c] = State::Ambiguous;
                }
                for &p in ps {
                    run.pstate[p] = State::Ambiguous;
                }
                continue;
            }
            run.area(&cs, ps);
        }
        // Чисте перейменування колбека в заголовку змінює точний ключ: залишки зіставляються
        // за грубим ключем, лише якщо він взаємно однозначний.
        let mut cg: BTreeMap<Area, Vec<usize>> = BTreeMap::new();
        for i in (0..child.len()).filter(|&i| depth[i] == level) {
            if run.cstate[i] != State::Open {
                continue;
            }
            let anchor = match child[i].parent {
                None => None,
                Some(p) => match run.cstate[p] {
                    State::Paired(q) => Some(q),
                    _ => continue,
                },
            };
            if let Some(t) = coarse_tail(child, i) {
                cg.entry((anchor, t)).or_default().push(i);
            }
        }
        for (area, cs) in cg {
            let ps: Vec<usize> = (0..parent.len())
                .filter(|&p| run.pstate[p] == State::Open)
                .filter(|&p| {
                    (parent[p].parent, coarse_tail(parent, p)) == (area.0, Some(area.1.clone()))
                })
                .collect();
            if ps.is_empty() {
                continue;
            }
            if crowded(child, parent, &cs, &ps) {
                for &c in &cs {
                    run.cstate[c] = State::Ambiguous;
                }
                for &p in &ps {
                    run.pstate[p] = State::Ambiguous;
                }
                continue;
            }
            run.area(&cs, &ps);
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
    // Спірні записи батька без пари теж зникли: колізія ключа не повинна ховати зникнення.
    let vanished = run.pstate.iter().any(|s| !matches!(s, State::Paired(_)));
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

pub use crate::source_kind::Parser;
/// Режим версії за фактичним ключем: код без аналізатора дає `Unsupported`.
pub use crate::source_kind::parser_of;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Походження кожного запису версії-дитини.
    Match(Vec<Origin>),
    /// Одну з версій не розібрано; `on_child` — яку саме.
    Failed {
        reason: &'static str,
        on_child: bool,
    },
    /// Перехід між мовами чи через непідтримуваний суфікс.
    Unsupported,
}

/// Причина в `historyIssues` для потрібної виключеної версії.
const GENERATED: &str = "generated";

type Described = Result<Rc<Vec<Descriptor>>, &'static str>;

/// Описи історичних версій з кешем за OID і режимом парсера: однаковий blob за різного режиму
/// (`.ts` → `.tsx`) розбирається окремо. Rust має викликатися з `rust_source::on_worker`.
pub struct Describer<R> {
    read: R,
    cache: HashMap<(String, Parser), Described>,
}

impl<R: FnMut(&[&str]) -> Vec<Option<Vec<u8>>>> Describer<R> {
    /// `read` повертає вміст blob за OID у порядку запиту; `None` — об'єкта немає.
    pub fn new(read: R) -> Self {
        Self {
            read,
            cache: HashMap::new(),
        }
    }

    /// Порівнює версію-дитину з версією-батьком (`(шлях, OID)`). `Err` — відсутній потрібний
    /// об'єкт: фатальна відмова, а не неповнота зіставлення.
    pub fn compare(
        &mut self,
        child: (&[u8], &str),
        parent: (&[u8], &str),
    ) -> Result<Outcome, String> {
        let (Some(pc), Some(pp)) = (parser_of(child.0), parser_of(parent.0)) else {
            return Ok(Outcome::Unsupported);
        };
        if (pc == Parser::Rust) != (pp == Parser::Rust) {
            return Ok(Outcome::Unsupported);
        }
        // Іменна ознака достатня без читання і не залежить від кешу за OID.
        for (key, on_child) in [(child.0, true), (parent.0, false)] {
            if crate::generated::by_name(key) {
                return Ok(Outcome::Failed {
                    reason: GENERATED,
                    on_child,
                });
            }
        }
        self.load(&[(child.1, pc, child.0), (parent.1, pp, parent.0)])?;
        let get = |oid: &str, mode| self.cache[&(oid.to_string(), mode)].clone();
        let c = match get(child.1, pc) {
            Ok(c) => c,
            Err(reason) => {
                return Ok(Outcome::Failed {
                    reason,
                    on_child: true,
                });
            }
        };
        let p = match get(parent.1, pp) {
            Ok(p) => p,
            Err(reason) => {
                return Ok(Outcome::Failed {
                    reason,
                    on_child: false,
                });
            }
        };
        Ok(Outcome::Match(match_versions(&c, &p)))
    }

    /// `wanted` — `(OID, режим, фактичний ключ версії)`.
    fn load(&mut self, wanted: &[(&str, Parser, &[u8])]) -> Result<(), String> {
        let mut missing: Vec<(&str, Parser, &[u8])> = Vec::new();
        for &(oid, mode, path) in wanted {
            if !self.cache.contains_key(&(oid.to_string(), mode))
                && !missing.iter().any(|m| (m.0, m.1) == (oid, mode))
            {
                missing.push((oid, mode, path));
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let mut oids: Vec<&str> = missing.iter().map(|m| m.0).collect();
        oids.dedup();
        let contents = (self.read)(&oids);
        let by_oid: HashMap<&str, &Option<Vec<u8>>> = oids.iter().copied().zip(&contents).collect();
        for (oid, mode, path) in missing {
            let Some(Some(content)) = by_oid.get(oid) else {
                return Err(format!("відсутній потрібний історичний об'єкт {oid}"));
            };
            // Фактичний ключ версії: усі суфікси одного режиму розбираються однаково.
            // Результат виключення за вмістом однаковий для всіх ключів одного режиму й OID.
            let described = if crate::generated::classify(path, content).is_some() {
                Err(GENERATED)
            } else {
                crate::functions_report::describe(path, content)
                    .map(Rc::new)
                    .map_err(|e| e.reason())
            };
            self.cache.insert((oid.to_string(), mode), described);
        }
        Ok(())
    }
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
    fn quoted_property_keys_identify_object_owners() {
        let obj = |a: &str, b: &str| {
            format!(
                "const h = {{ 'pre-save': {{ run() {{ {a} }} }}, 'post-save': {{ run() {{ {b} }} }} }};\n"
            )
        };
        assert_eq!(
            summary("a.ts", &obj("2", "1"), &obj("1", "1")),
            ["run:changed", "run:same"]
        );
    }

    #[test]
    fn quoting_a_property_key_keeps_the_owner() {
        let obj = |k: &str| {
            format!(
                "const h = {{ {k}: {{ run(f: boolean) {{ if (f) return 1; return 0; }} }} }};\n"
            )
        };
        assert_eq!(summary("a.ts", &obj("'save'"), &obj("save")), ["run:same"]);
    }

    #[test]
    fn repeated_key_uses_unique_exact_pairs_then_the_last_remainder() {
        let dup_parent = "fn m() { 1 }\nfn m() { 2 }\n";
        let dup_child = "fn m() { 2 }\nfn m() { 3 }\n";
        assert_eq!(
            summary("a.rs", dup_child, dup_parent),
            ["m:same", "m:changed"]
        );
        let none = "fn m() { 4 }\nfn m() { 5 }\n";
        assert_eq!(
            summary("a.rs", none, dup_parent),
            ["m:ambiguous", "m:ambiguous"]
        );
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
    fn inserting_an_else_if_arm_keeps_the_identity_of_saved_arms() {
        let parent =
            "fn outer(a: bool, b: bool) { if a { 1 } else if b { fn run() { 1 } } else { 3 } }\n";
        let child = "fn outer(a: bool, b: bool) { if a { 1 } else if c { 2 } else if b { fn run() { 1 } } else { 3 } }\n";
        assert_eq!(
            summary("a.rs", child, parent),
            ["outer:changed", "run:same"]
        );
        // Однакові заголовки гілок — колізія областей, а не збіг за порядком.
        let twins = "fn o(a: bool) { if a { fn r() { 1 } } if a { fn r() { 1 } } }\n";
        let edited = twins.replacen("{ 1 }", "{ 2 }", 1);
        assert_eq!(
            summary("a.rs", &edited, twins),
            ["o:same", "r:ambiguous", "r:ambiguous"]
        );
    }

    #[test]
    fn static_and_instance_methods_of_one_class_keep_their_own_history() {
        let parent = "class C { static run(a: number) { if (a) { return 1; } return 0; } run(a: number) { if (a) { return 1; } return 0; } }\n";
        let child = parent.replace("return 1", "return 2");
        assert_eq!(
            summary("a.ts", &child, parent),
            ["run:changed", "run:changed"]
        );
    }

    #[test]
    fn declaration_and_bound_value_are_different_kinds() {
        let parent = "export function f(x: boolean) { if (x) { return 1; } return 0; }\n";
        let child = "export const f = (x: boolean) => { if (x) { return 2; } return 0; };\n";
        assert_eq!(summary("a.ts", child, parent), ["f:ambiguous"]);
    }

    #[test]
    fn named_callback_and_declaration_are_different_kinds() {
        let body = "if (x) { return 1; } return 0;";
        let parent = format!(
            "function handle(x: boolean) {{ {body} }}\nregister(function handle(x: boolean) {{ {body} }});\n"
        );
        let child = parent.replacen("return 1", "return 2", 1);
        assert_eq!(
            summary("a.ts", &child, &parent),
            ["handle:changed", "handle:same"]
        );
    }

    #[test]
    fn functions_inside_decorators_belong_to_themselves() {
        let parent = "class C {\n  @decorate(function setup(flag: boolean) { if (flag) { return 1; } return 0; })\n  method(a: boolean) { if (a) { return 1; } return 0; }\n}\n";
        let child = parent.replacen("return 1", "return 2", 1);
        let mut got = summary("a.ts", &child, parent);
        got.sort();
        assert_eq!(got, ["method:same", "setup:changed"]);
    }

    #[test]
    fn creation_split_and_merge() {
        let parent = "fn keep() { 1 }\n";
        let added = "fn keep() { 2 }\nfn fresh() { 3 }\n";
        assert_eq!(
            summary("a.rs", added, parent),
            ["keep:changed", "fresh:created"]
        );
        assert_eq!(
            summary("a.rs", "fn n() {}\n", "const X: u8 = 1;\n"),
            ["n:created"]
        );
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
    fn callback_body_edit_in_loop_header_keeps_its_history() {
        let parent = "for (const v of [1, 2].filter(function accept(x) { if (x > 0) return true; return false; })) { use(v); }\n";
        let child = parent.replace("x > 0", "x > 1");
        assert_eq!(summary("a.ts", &child, parent), ["accept:changed"]);
        let in_if = "if ([1].some(function accept(x) { return x > 0; })) { run(); }\n";
        assert_eq!(
            summary("a.ts", &in_if.replace("x > 0", "x > 1"), in_if),
            ["accept:changed"]
        );
    }

    #[test]
    fn loops_over_identical_headers_keep_callbacks_apart() {
        let mk = |n: u32, name: &str| {
            format!(
                "for (const x of values.filter(function {name}(v) {{ return v > {n}; }})) {{ use(x); }}\nfor (const x of values.filter(function negative(v) {{ return v < 0; }})) {{ use(x); }}\n"
            )
        };
        let parent = mk(0, "positive");
        assert_eq!(
            summary("a.ts", &mk(1, "positive"), &parent),
            ["positive:changed", "negative:same"]
        );
        assert_eq!(
            summary("a.ts", &mk(0, "accept"), &parent),
            ["accept:changed", "negative:same"]
        );
    }

    #[test]
    fn anonymous_owners_of_different_kinds_are_matched_by_kind() {
        let parent = "register({ run() { return 1; } }, class { run() { return 1; } });\n";
        let child = "register({ run() { return 2; } }, class { run() { return 3; } });\n";
        assert_eq!(
            summary("a.ts", child, parent),
            ["run:changed", "run:changed"]
        );
        let one = "register({ run() { return 2; } }, class { run() { return 1; } });\n";
        assert_eq!(summary("a.ts", one, parent), ["run:changed", "run:same"]);
    }

    #[test]
    fn indistinguishable_anonymous_owners_make_their_records_ambiguous() {
        let parent = "register({ run() { return 1; } }, { run() { return 1; } });\n";
        let child = "register({ run() { return 2; } }, { run() { return 1; } });\n";
        assert_eq!(
            summary("a.ts", child, parent),
            ["run:ambiguous", "run:ambiguous"]
        );
    }

    #[test]
    fn quoted_method_keys_keep_their_identity() {
        let parent =
            "class App { \"do-work\"(flag: boolean) { if (flag) { return 1; } return 0; } }\n";
        let child = parent.replace("return 1", "return 2");
        assert_eq!(summary("a.ts", &child, parent), ["do-work:changed"]);
        let renamed = parent.replace("do-work", "do-more");
        assert_eq!(summary("a.ts", &renamed, parent), ["do-more:changed"]);
    }

    #[test]
    fn unnamed_records_need_a_unique_text_match() {
        let parent = "export default function () { return 1; }\n";
        assert_eq!(summary("a.ts", parent, parent), [":same"]);
        let edited = "export default function () { return 2; }\n";
        assert_eq!(summary("a.ts", edited, parent), [":ambiguous"]);
    }

    #[test]
    fn sibling_declarator_keeps_the_function_text() {
        let parent = "export const f = (flag: boolean) => { if (flag) { return 1; } return 0; };\n";
        let child = parent.replace(";\n", ", revision = 1;\n");
        assert_eq!(summary("a.ts", &child, parent), ["f:same"]);
    }

    #[test]
    fn anonymous_class_header_ignores_spacing_around_delimiters() {
        let parent = "register(class extends mixin(Base,Other) { run(flag: boolean) { if (flag) { return 1; } return 0; } });\n";
        let child = parent.replace("Base,Other", "Base, Other");
        assert_eq!(summary("a.ts", &child, parent), ["run:same"]);
    }

    #[test]
    fn named_function_expressions_are_keyed_by_their_bindings() {
        let parent = "export const first = function work(flag: boolean) { if (flag) { return 1; } return 0; };\n\
                      export const second = function work(flag: boolean) { if (flag) { return 2; } return 0; };\n";
        let child = parent
            .replace("return 1", "return 3")
            .replace("return 2", "return 4");
        assert_eq!(
            summary("a.ts", &child, parent),
            ["first:changed", "second:changed"]
        );
        let (_, o) = versions("a.ts", &child, parent);
        assert_eq!(
            o,
            [
                Origin::Continues {
                    parent: 0,
                    changed: true
                },
                Origin::Continues {
                    parent: 1,
                    changed: true
                }
            ]
        );
    }

    #[test]
    fn rust_local_functions_in_then_and_else_branches_stay_apart() {
        let parent = "fn outer(c: bool) { if c { fn run(f: bool) { if f { 1 } else { 0 } } run(c) } else { fn run(f: bool) { if f { 2 } else { 0 } } run(c) } }\n";
        let child = parent.replace("{ 1 }", "{ 3 }").replace("{ 2 }", "{ 4 }");
        assert_eq!(
            summary("a.rs", &child, parent),
            ["outer:same", "run:changed", "run:changed"]
        );
    }

    #[test]
    fn typescript_branches_keep_their_own_bindings() {
        let parent = "function outer(kind: boolean) { if (kind) { const run = (flag: boolean) => { if (flag) { return 1; } return 0; }; return run(kind); } else { const run = (flag: boolean) => { if (flag) { return 2; } return 0; }; return run(kind); } }\n";
        let child = parent
            .replace("return 1", "return 3")
            .replace("return 2", "return 4");
        assert_eq!(
            summary("a.ts", &child, parent),
            ["outer:same", "run:changed", "run:changed"]
        );
    }

    #[test]
    fn static_member_assignments_are_keyed_by_their_written_path() {
        let body = "(flag: boolean) => { if (flag) { return 1; } return 0; }";
        let parent = format!("handlers.run = {body};\nother.run = {body};\n");
        let child = parent.replacen("return 1", "return 2", 1);
        assert_eq!(
            summary("a.ts", &child, &parent),
            ["handlers.run:changed", "other.run:same"]
        );
    }

    #[test]
    fn trivia_inside_a_member_path_keeps_the_binding_history() {
        let body = "(flag: boolean) => { if (flag) { return 1; } return 0; }";
        let parent = format!("handlers.run = {body};\n");
        let child = format!("handlers /* callback */ .run = {body};\n");
        assert_eq!(summary("a.ts", &child, &parent), ["handlers.run:changed"]);
    }

    #[test]
    fn typescript_switch_cases_keep_their_own_local_functions() {
        let arrow = "const evaluate = (flag: boolean) => { if (flag) return 1; return 0; };";
        let parent = format!(
            "function pick(mode: string) {{ switch (mode) {{ case \"a\": {{ {arrow} return evaluate(true); }} case \"b\": {{ {arrow} return evaluate(false); }} }} }}\n"
        );
        let child = parent.replacen("return 1", "return 2", 1);
        assert_eq!(
            summary("a.ts", &child, &parent),
            ["pick:same", "evaluate:changed", "evaluate:same"]
        );
    }

    #[test]
    fn spaced_member_path_rename_is_a_clean_rename() {
        let body = "(flag: boolean) => { if (flag) { return 1; } return 0; }";
        let parent = format!("handlers . old = {body};\n");
        let child = parent.replace("old", "fresh");
        let got = summary("a.ts", &child, &parent);
        assert_eq!(got.len(), 1);
        assert!(got[0].ends_with(":changed"), "{got:?}");
    }

    #[test]
    fn anonymous_classes_differ_by_implements_and_bound_classes_by_binding() {
        let method = "run(flag: boolean) { if (flag) { return 1; } return 0; }";
        let parent = format!(
            "install(class implements A {{ {method} }}, class implements B {{ {method} }});\n"
        );
        let child = parent.replacen("return 1", "return 2", 1);
        assert_eq!(
            summary("a.ts", &child, &parent),
            ["run:changed", "run:same"]
        );
        let bound = format!(
            "export const First = class Impl {{ {method} }};\nexport const Second = class Impl {{ {method} }};\n"
        );
        let edited = bound.replace("return 1", "return 3");
        assert_eq!(
            summary("a.ts", &edited, &bound),
            ["run:changed", "run:changed"]
        );
    }

    #[test]
    fn shared_declaration_modifier_belongs_to_the_records_not_the_owner() {
        let parent = "function outer() { const first = (a: boolean) => { if (a) { return 1; } return 0; }, second = (b: boolean) => { if (b) { return 2; } return 0; }; return first(true) + second(true); }\n";
        let child = parent.replace("const first", "let first");
        assert_eq!(
            summary("a.ts", &child, parent),
            ["outer:same", "first:changed", "second:changed"]
        );
    }

    #[test]
    fn describer_keys_cache_by_mode_and_checks_names_before_it() {
        let blob = "export function f(a: number) { return a; }\n";
        let mut d = Describer::new(|oids: &[&str]| {
            oids.iter()
                .map(|_| Some(blob.as_bytes().to_vec()))
                .collect()
        });
        // Один OID: TS-режим допускає анотацію, JS-режим — ні.
        assert!(matches!(
            d.compare((b"a.ts", "x"), (b"b.mts", "x")),
            Ok(Outcome::Match(_))
        ));
        assert_eq!(
            d.compare((b"a.js", "x"), (b"b.ts", "x")).unwrap(),
            Outcome::Failed {
                reason: "syntax-error",
                on_child: true
            }
        );
        assert_eq!(
            d.compare((b"a.ts", "x"), (b"b.cjs", "x")).unwrap(),
            Outcome::Failed {
                reason: "syntax-error",
                on_child: false
            }
        );
        // Іменна ознака працює й після того, як той самий режим уже в кеші.
        assert_eq!(
            d.compare((b"a.min.mts", "x"), (b"b.ts", "x")).unwrap(),
            Outcome::Failed {
                reason: "generated",
                on_child: true
            }
        );
        assert_eq!(
            d.compare((b"a.ts", "x"), (b"b.generated.cts", "x"))
                .unwrap(),
            Outcome::Failed {
                reason: "generated",
                on_child: false
            }
        );
        assert_eq!(
            d.compare((b"a.js", "x"), (b"b.rs", "x")).unwrap(),
            Outcome::Unsupported
        );
    }

    #[test]
    fn a_key_collision_does_not_hide_a_vanished_record() {
        let parent = "#[cfg(target_os = \"linux\")]\nfn run() { a(); }\n#[cfg(target_os = \"windows\")]\nfn run() { b(); }\n#[cfg(target_os = \"macos\")]\nfn run() { c(); }\nfn solo() { d(); }\n";
        let child = "#[cfg(target_os = \"linux\")]\nfn run() { a(1); }\n#[cfg(target_os = \"windows\")]\nfn run() { b(1); }\n#[cfg(target_os = \"macos\")]\nfn dispatch() { c(1); }\nfn solo() { d(); }\n";
        let got = summary("a.rs", child, parent);
        assert_eq!(
            got,
            [
                "run:ambiguous",
                "run:ambiguous",
                "dispatch:ambiguous",
                "solo:same"
            ]
        );
    }
}
