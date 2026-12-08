//! Методика `rust-cyclomatic` 1: синтаксичний підрахунок для одного написаного файла Rust.
//! Макроси не розгортаються, `cfg` не обчислюється. Зміна правил потребує нової версії.

use syn::visit::{self, Visit};

use crate::function_metrics::{Attribution, Ledger, Nodes};
use crate::rust_functions::node_key;
use crate::rust_source;
use crate::ts_source::ScoreError;

pub fn score(content: &[u8]) -> Result<u64, ScoreError> {
    rust_source::with_file(content, |parsed| {
        let mut counter = Counter {
            total: 0,
            owners: None,
        };
        counter.visit_file(&parsed.file);
        counter.total
    })
}

/// Розподіляє ті самі прирости між власниками на вже допущеному дереві; бал файла дорівнює
/// сумі внесків усіх записів і `outside` в `ledger`.
pub fn distribute(file: &syn::File, nodes: &Nodes, ledger: &mut Ledger) {
    let mut counter = Counter {
        total: 0,
        owners: Some(Attribution::new(ledger, nodes)),
    };
    counter.visit_file(file);
}

/// Накопичений бал; код поза функціями (ініціалізатори `const` і `static`) не має базового значення.
struct Counter<'l> {
    total: u64,
    owners: Option<Attribution<'l>>,
}

impl Counter<'_> {
    fn bump(&mut self) {
        self.total += 1;
        if let Some(o) = &mut self.owners {
            o.add(1, 0);
        }
    }

    /// Функція з записом стає власником до базового бала; решта успадковує.
    fn owned(&mut self, sig: &syn::Signature, f: impl FnOnce(&mut Self)) {
        let previous = self.owners.as_mut().map(|o| o.enter(node_key(sig)));
        f(self);
        if let (Some(o), Some(p)) = (&mut self.owners, previous) {
            o.leave(p);
        }
    }
}

impl<'ast> Visit<'ast> for Counter<'_> {
    fn visit_item_fn(&mut self, i: &'ast syn::ItemFn) {
        self.owned(&i.sig, |c| {
            c.bump();
            visit::visit_item_fn(c, i);
        });
    }

    fn visit_impl_item_fn(&mut self, i: &'ast syn::ImplItemFn) {
        self.owned(&i.sig, |c| {
            c.bump();
            visit::visit_impl_item_fn(c, i);
        });
    }

    /// Декларація трейта без типового тіла нічого не дає. Вільні `extern`-декларації
    /// (`ForeignItemFn`) тіла не мають і сюди не потрапляють.
    fn visit_trait_item_fn(&mut self, i: &'ast syn::TraitItemFn) {
        self.owned(&i.sig, |c| {
            if i.default.is_some() {
                c.bump();
            }
            visit::visit_trait_item_fn(c, i);
        });
    }

    fn visit_expr_closure(&mut self, i: &'ast syn::ExprClosure) {
        self.bump();
        visit::visit_expr_closure(self, i);
    }

    /// Покриває `if let` і кожну `else if` (вона вкладений `ExprIf`); сама `else` нічого не дає.
    fn visit_expr_if(&mut self, i: &'ast syn::ExprIf) {
        self.bump();
        visit::visit_expr_if(self, i);
    }

    fn visit_expr_while(&mut self, i: &'ast syn::ExprWhile) {
        self.bump();
        visit::visit_expr_while(self, i);
    }

    fn visit_expr_for_loop(&mut self, i: &'ast syn::ExprForLoop) {
        self.bump();
        visit::visit_expr_for_loop(self, i);
    }

    fn visit_expr_loop(&mut self, i: &'ast syn::ExprLoop) {
        self.bump();
        visit::visit_expr_loop(self, i);
    }

    fn visit_local(&mut self, i: &'ast syn::Local) {
        if i.init.as_ref().is_some_and(|init| init.diverge.is_some()) {
            self.bump();
        }
        visit::visit_local(self, i);
    }

    /// Кожна гілка `match` (також `_`); сам `match` нічого не дає.
    fn visit_arm(&mut self, i: &'ast syn::Arm) {
        self.bump();
        visit::visit_arm(self, i);
    }

    /// Guard гілки: у `syn` він є шаблоном `Pat::Guard`.
    fn visit_pat_guard(&mut self, i: &'ast syn::PatGuard) {
        self.bump();
        visit::visit_pat_guard(self, i);
    }

    /// Лише `&&` і `||` (також у `let`-ланцюгу); побітові `&` і `|` балів не дають.
    fn visit_expr_binary(&mut self, i: &'ast syn::ExprBinary) {
        if matches!(i.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) {
            self.bump();
        }
        visit::visit_expr_binary(self, i);
    }

    // Нульові області: вміст макросів, атрибути, позиції типів і константні параметри.
    fn visit_macro(&mut self, _: &'ast syn::Macro) {}
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}
    fn visit_type(&mut self, _: &'ast syn::Type) {}
    fn visit_generic_argument(&mut self, _: &'ast syn::GenericArgument) {}
    fn visit_const_param(&mut self, _: &'ast syn::ConstParam) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rs(src: &str) -> u64 {
        score(src.as_bytes()).unwrap()
    }

    #[test]
    fn zero_is_a_valid_score() {
        assert_eq!(rs(""), 0);
        assert_eq!(rs("const X: u8 = 1; struct S;"), 0);
    }

    #[test]
    fn function_forms_count_when_they_have_a_body() {
        assert_eq!(rs("fn f() { fn g() {} }"), 2);
        assert_eq!(rs("struct S; impl S { fn a(&self) {} fn b() {} }"), 2);
        assert_eq!(rs("trait T { fn a(); fn b() {} }"), 1);
        assert_eq!(rs("unsafe extern \"C\" { fn a(); }"), 0);
        assert_eq!(rs("fn f() { let c = |x| x; let d = || {}; }"), 3);
    }

    #[test]
    fn branches_and_loops_add_one_each() {
        assert_eq!(rs("fn f(a: bool) { if a {} else if a {} else {} }"), 3);
        assert_eq!(rs("fn f(a: Option<u8>) { if let Some(_) = a {} }"), 2);
        assert_eq!(rs("fn f(a: Option<u8>) { while let Some(_) = a {} }"), 2);
        assert_eq!(rs("fn f(a: bool) { while a {} for _ in a {} loop {} }"), 4);
        assert_eq!(
            rs("fn f(a: Option<u8>) { let Some(_) = a else { return }; }"),
            2
        );
        assert_eq!(rs("fn f(a: Option<u8>) { let _ = a; }"), 1);
    }

    #[test]
    fn match_counts_arms_and_guards_but_not_itself() {
        assert_eq!(rs("fn f(a: u8) { match a {} }"), 1);
        assert_eq!(rs("fn f(a: u8) { match a { 0 => 1, _ => 2 }; }"), 3);
        assert_eq!(
            rs("fn f(a: u8) { match a { n if n > 1 => 1, _ => 2 }; }"),
            4
        );
    }

    #[test]
    fn only_logical_operators_count() {
        assert_eq!(rs("fn f(a: bool, b: bool) { let _ = a && b || a; }"), 3);
        assert_eq!(rs("fn f(a: u8, b: u8) { let _ = a & b | a ^ b; }"), 1);
        assert_eq!(
            rs("fn f(a: Option<u8>, b: bool) { if let Some(_) = a && b {} }"),
            3
        );
        assert_eq!(rs("fn f(a: u8) { match a { 1 | 2 => {} _ => {} } }"), 3);
    }

    #[test]
    fn non_incrementing_constructs_score_zero() {
        let body = "x?; return; loop { break; continue; } async {}; unsafe {}; const {}; x.await;";
        assert_eq!(rs(&format!("fn f() {{ {body} }}")), 2);
        assert_eq!(rs("fn f() { 'a: loop { break 'a; } }"), 2);
        assert_eq!(rs("fn f() { become g(); }"), 1);
    }

    #[test]
    fn macros_attributes_and_types_are_zero() {
        assert_eq!(rs("fn f(a: bool) { assert!(a && a || a); }"), 1);
        assert_eq!(rs("fn f(a: u8) { matches!(a, 1 if a > 0); }"), 1);
        assert_eq!(rs("macro_rules! m { () => { if a { 1 } else { 2 } }; }"), 0);
        assert_eq!(rs("#[cfg(all(a, b))] fn f() {}"), 1);
        assert_eq!(rs("#[doc = if_it_were()] fn f() {}"), 1);
        assert_eq!(
            rs("fn f() -> [u8; { if true { 1 } else { 2 } }] { [0] }"),
            1
        );
        assert_eq!(rs("fn f() { let _ = g::<{ 1 + (|| 1)() }>(); }"), 1);
        assert_eq!(
            rs("struct S<const N: usize = { if true { 1 } else { 2 } }>;"),
            0
        );
    }

    #[test]
    fn cfg_test_code_and_initializers_are_counted() {
        assert_eq!(
            rs("#[cfg(test)] mod t { #[test] fn a() { if true {} } }"),
            2
        );
        assert_eq!(rs("const C: u8 = if true { 1 } else { 2 };"), 1);
        assert_eq!(rs("static S: fn() = || {};"), 1);
    }

    #[test]
    fn nested_executable_expressions_are_counted_once() {
        assert_eq!(
            rs("fn f(a: bool) { if a { for _ in 0..1 { g(|| a || a); } } }"),
            5
        );
    }

    #[test]
    fn failures_have_distinct_reasons() {
        assert_eq!(score(b"fn f() {\xff}"), Err(ScoreError::InvalidUtf8));
        assert_eq!(score(b"fn async() {}"), Err(ScoreError::Syntax));
        assert_eq!(rs("fn gen() {}"), 1);
    }

    #[test]
    fn corpus_matches_expected_tsv() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-cyclomatic");
        let table = std::fs::read_to_string(dir.join("expected.tsv")).unwrap();
        let mut rows = 0;
        for line in table.lines().skip(1) {
            let cols: Vec<&str> = line.split('\t').collect();
            let content = std::fs::read(dir.join(cols[0])).unwrap();
            let expected: u64 = cols[2].parse().unwrap();
            assert_eq!(score(&content), Ok(expected), "{}", cols[0]);
            rows += 1;
        }
        assert_eq!(rows, 2);
    }

    #[test]
    fn control_example_b_from_cognitive_corpus() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/rust-cognitive/example-b.rs");
        assert_eq!(score(&std::fs::read(path).unwrap()), Ok(4));
    }
}
