//! Методика `rust-cognitive` 1: синтаксичний підрахунок когнітивної складності одного написаного
//! файла Rust. Макроси не розгортаються, `cfg` не обчислюється. Зміна правил потребує нової версії.
//!
//! Рахує керування потоком, рівні вкладеності, логічні послідовності та прямі самовиклики.

use syn::visit::{self, Visit};

use crate::function_metrics::{Attribution, Ledger, Nodes};
use crate::rust_functions::node_key;
use crate::rust_source;
use crate::ts_source::ScoreError;

pub fn score(content: &[u8]) -> Result<u64, ScoreError> {
    rust_source::with_file(content, |parsed| {
        let mut counter = Counter {
            total: 0,
            nesting: 0,
            in_function: false,
            last_op: None,
            target: None,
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
        nesting: 0,
        in_function: false,
        last_op: None,
        target: None,
        owners: Some(Attribution::new(ledger, nodes)),
    };
    counter.visit_file(file);
}

struct Counter<'l> {
    total: u64,
    /// Поточний рівень: `structural` додає його до базового `+1`.
    nesting: u64,
    in_function: bool,
    /// Останній оператор поточної логічної послідовності (`true` — `&&`).
    last_op: Option<bool>,
    /// Тіло, відносно якого розпізнається прямий самовиклик; `None` — самовиклику немає.
    target: Option<Target>,
    owners: Option<Attribution<'l>>,
}

/// `r#walk` і `walk` позначають те саме ім'я.
fn plain(i: &syn::Ident) -> String {
    let s = i.to_string();
    s.strip_prefix("r#").map_or(s.clone(), str::to_owned)
}

/// Синтаксична ціль самовиклику найближчого тіла.
#[derive(Clone)]
struct Target {
    name: String,
    /// Метод: розпізнаються `self.name(..)` (лише з отримувачем) і `Self::name(..)`;
    /// інакше — просте `name(..)`.
    method: bool,
    receiver: bool,
}

impl Target {
    fn free(sig: &syn::Signature) -> Self {
        Target {
            name: plain(&sig.ident),
            method: false,
            receiver: false,
        }
    }

    fn method(sig: &syn::Signature) -> Self {
        Target {
            name: plain(&sig.ident),
            method: true,
            receiver: sig.receiver().is_some(),
        }
    }

    fn calls(&self, func: &syn::Expr) -> bool {
        let syn::Expr::Path(p) = func else {
            return false;
        };
        if p.qself.is_some() || p.path.leading_colon.is_some() {
            return false;
        }
        let names: Vec<String> = p.path.segments.iter().map(|s| plain(&s.ident)).collect();
        if self.method {
            names == ["Self", self.name.as_str()]
        } else {
            names == [self.name.as_str()]
        }
    }

    fn calls_method(&self, call: &syn::ExprMethodCall) -> bool {
        self.method
            && self.receiver
            && plain(&call.method) == self.name
            && matches!(&*call.receiver, syn::Expr::Path(p)
                if p.qself.is_none() && p.path.is_ident("self"))
    }
}

impl Counter<'_> {
    fn add(&mut self, score: u64) {
        self.total += score;
        if let Some(o) = &mut self.owners {
            o.add(0, score);
        }
    }

    /// Виконує `f` у контексті нової функції чи замикання. Вона входить на рівень глибше лише
    /// всередині іншої функції чи конструкції з підвищеним рівнем; `top` (метод `impl` чи
    /// трейта) і код поза функціями починають з нуля. Попередній контекст відновлюється.
    fn function(
        &mut self,
        top: bool,
        target: Option<Target>,
        key: Option<(u32, u32)>,
        f: impl FnOnce(&mut Self),
    ) {
        let owner = key.and_then(|k| self.owners.as_mut().map(|o| o.enter(k)));
        let saved = (self.nesting, self.in_function, self.target.take());
        self.target = target;
        if top || !(self.in_function || self.nesting > 0) {
            self.nesting = 0;
        } else {
            self.nesting += 1;
        }
        self.in_function = true;
        f(self);
        (self.nesting, self.in_function, self.target) = saved;
        if let (Some(o), Some(p)) = (&mut self.owners, owner) {
            o.leave(p);
        }
    }

    /// Ініціалізатор іменованого `const` чи `static`: окремий контекст із нульовим рівнем.
    fn initializer(&mut self, f: impl FnOnce(&mut Self)) {
        let saved = (self.nesting, self.in_function, self.target.take());
        self.nesting = 0;
        self.in_function = false;
        f(self);
        (self.nesting, self.in_function, self.target) = saved;
    }

    /// Операнди зв'язаної послідовності та прозорі дужки ділять `last_op`; решта виразів
    /// відмежовує внутрішні послідовності.
    fn sequence(&mut self, i: &syn::Expr) {
        match i {
            syn::Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => {
                let and = matches!(b.op, syn::BinOp::And(_));
                self.sequence(&b.left);
                if self.last_op != Some(and) {
                    self.add(1);
                    self.last_op = Some(and);
                }
                self.sequence(&b.right);
            }
            syn::Expr::Paren(p) => self.sequence(&p.expr),
            syn::Expr::Group(g) => self.sequence(&g.expr),
            _ => {
                let saved = self.last_op.take();
                visit::visit_expr(self, i);
                self.last_op = saved;
            }
        }
    }

    fn structural(&mut self) {
        self.add(1 + self.nesting);
    }

    fn nested(&mut self, f: impl FnOnce(&mut Self)) {
        self.nesting += 1;
        f(self);
        self.nesting -= 1;
    }

    /// Ланцюг `if`: початковий `if` дає `1 + рівень`, кожна `else if` і `else` — фіксований `+1`.
    /// Тіла всіх гілок ланцюга обходяться на однаковому рівні, тому `else if` не рахується як
    /// вкладений `if`.
    fn if_chain(&mut self, it: &syn::ExprIf, is_else_if: bool) {
        if is_else_if {
            self.add(1);
        } else {
            self.structural();
        }
        self.visit_expr(&it.cond);
        self.nested(|c| c.visit_block(&it.then_branch));
        match it.else_branch.as_ref().map(|(_, e)| &**e) {
            Some(syn::Expr::If(next)) => self.if_chain(next, true),
            Some(other) => {
                self.add(1);
                self.nested(|c| c.visit_expr(other));
            }
            None => {}
        }
    }
}

impl<'ast> Visit<'ast> for Counter<'_> {
    fn visit_item_fn(&mut self, i: &'ast syn::ItemFn) {
        self.function(
            false,
            Some(Target::free(&i.sig)),
            Some(node_key(&i.sig)),
            |c| visit::visit_item_fn(c, i),
        );
    }

    fn visit_impl_item_fn(&mut self, i: &'ast syn::ImplItemFn) {
        self.function(
            true,
            Some(Target::method(&i.sig)),
            Some(node_key(&i.sig)),
            |c| visit::visit_impl_item_fn(c, i),
        );
    }

    fn visit_trait_item_fn(&mut self, i: &'ast syn::TraitItemFn) {
        self.function(
            true,
            Some(Target::method(&i.sig)),
            Some(node_key(&i.sig)),
            |c| visit::visit_trait_item_fn(c, i),
        );
    }

    fn visit_expr_closure(&mut self, i: &'ast syn::ExprClosure) {
        self.function(false, None, None, |c| visit::visit_expr_closure(c, i));
    }

    /// Модуль не успадковує рівень і ціль самовиклику оточення.
    fn visit_item_mod(&mut self, i: &'ast syn::ItemMod) {
        self.initializer(|c| visit::visit_item_mod(c, i));
    }

    fn visit_item_const(&mut self, i: &'ast syn::ItemConst) {
        self.initializer(|c| visit::visit_item_const(c, i));
    }

    fn visit_item_static(&mut self, i: &'ast syn::ItemStatic) {
        self.initializer(|c| visit::visit_item_static(c, i));
    }

    fn visit_impl_item_const(&mut self, i: &'ast syn::ImplItemConst) {
        self.initializer(|c| visit::visit_impl_item_const(c, i));
    }

    fn visit_trait_item_const(&mut self, i: &'ast syn::TraitItemConst) {
        self.initializer(|c| visit::visit_trait_item_const(c, i));
    }

    /// Логічна послідовність: дужки прозорі, будь-який інший вираз (виклик, заперечення,
    /// приведення типу тощо) відмежовує внутрішню послідовність і повертає зовнішню як була.
    fn visit_expr(&mut self, i: &'ast syn::Expr) {
        // Кожен вираз, досягнутий не через операнд чи дужки послідовності, починає власну.
        let saved = self.last_op.take();
        self.sequence(i);
        self.last_op = saved;
    }

    /// Прямий самовиклик: `name(..)` у функції, `Self::name(..)` у методі.
    fn visit_expr_call(&mut self, i: &'ast syn::ExprCall) {
        if self.target.as_ref().is_some_and(|t| t.calls(&i.func)) {
            self.add(1);
        }
        visit::visit_expr_call(self, i);
    }

    /// `self.name(..)` у методі з отримувачем, також із turbofish.
    fn visit_expr_method_call(&mut self, i: &'ast syn::ExprMethodCall) {
        if self.target.as_ref().is_some_and(|t| t.calls_method(i)) {
            self.add(1);
        }
        visit::visit_expr_method_call(self, i);
    }

    fn visit_expr_if(&mut self, i: &'ast syn::ExprIf) {
        self.if_chain(i, false);
    }

    /// Заголовок (умова) — на вхідному рівні, тіло — на рівень глибше.
    fn visit_expr_while(&mut self, i: &'ast syn::ExprWhile) {
        self.structural();
        self.visit_expr(&i.cond);
        self.nested(|c| c.visit_block(&i.body));
    }

    fn visit_expr_for_loop(&mut self, i: &'ast syn::ExprForLoop) {
        self.structural();
        self.visit_pat(&i.pat);
        self.visit_expr(&i.expr);
        self.nested(|c| c.visit_block(&i.body));
    }

    fn visit_expr_loop(&mut self, i: &'ast syn::ExprLoop) {
        self.structural();
        self.nested(|c| c.visit_block(&i.body));
    }

    /// Увесь `match` дає 1 незалежно від рівня; вираз вибору — на вхідному рівні.
    fn visit_expr_match(&mut self, i: &'ast syn::ExprMatch) {
        self.add(1);
        self.visit_expr(&i.expr);
        for arm in &i.arms {
            self.visit_arm(arm);
        }
    }

    /// Шаблон і guard (він частина шаблона) — на вхідному рівні, тіло гілки — на рівень глибше.
    fn visit_arm(&mut self, i: &'ast syn::Arm) {
        self.visit_pat(&i.pat);
        self.nested(|c| c.visit_expr(&i.body));
    }

    /// `let … else`: ініціалізатор на вхідному рівні, блок `else` — на рівень глибше.
    fn visit_local(&mut self, i: &'ast syn::Local) {
        let Some(init) = i.init.as_ref().filter(|init| init.diverge.is_some()) else {
            return visit::visit_local(self, i);
        };
        self.structural();
        self.visit_pat(&i.pat);
        self.visit_expr(&init.expr);
        if let Some((_, diverge)) = &init.diverge {
            self.nested(|c| c.visit_expr(diverge));
        }
    }

    fn visit_expr_break(&mut self, i: &'ast syn::ExprBreak) {
        if i.label.is_some() {
            self.add(1);
        }
        visit::visit_expr_break(self, i);
    }

    fn visit_expr_continue(&mut self, i: &'ast syn::ExprContinue) {
        if i.label.is_some() {
            self.add(1);
        }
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
    fn straight_code_scores_zero() {
        assert_eq!(rs(""), 0);
        assert_eq!(rs("fn f(a: u8) -> u8 { let b = a + 1; b }"), 0);
        let body = "x?; return; loop_free(); async {}; unsafe {}; const {}; x.await; try_it();";
        assert_eq!(rs(&format!("fn f() {{ {body} }}")), 0);
    }

    #[test]
    fn initial_constructs_cost_one_plus_level() {
        assert_eq!(rs("fn f(a: bool) { if a {} }"), 1);
        assert_eq!(rs("fn f(a: Option<u8>) { if let Some(_) = a {} }"), 1);
        assert_eq!(rs("fn f(a: bool) { while a {} }"), 1);
        assert_eq!(rs("fn f(a: Option<u8>) { while let Some(_) = a {} }"), 1);
        assert_eq!(rs("fn f(a: bool) { for _ in a {} }"), 1);
        assert_eq!(rs("fn f() { loop {} }"), 1);
        assert_eq!(
            rs("fn f(a: Option<u8>) { let Some(_) = a else { return }; }"),
            1
        );
        // Тіло циклу — рівень 1: `if` у ньому дає 2.
        assert_eq!(rs("fn f(a: bool) { loop { if a {} } }"), 3);
        assert_eq!(rs("fn f(a: bool) { while a { while a {} } }"), 3);
    }

    #[test]
    fn if_chain_bodies_share_one_level() {
        assert_eq!(rs("fn f(a: bool) { if a {} else if a {} else {} }"), 3);
        // Тіла `if`, `else if` і `else` — рівень 1, тож вкладений `if` скрізь дає 2.
        assert_eq!(rs("fn f(a: bool) { if a { if a {} } }"), 3);
        assert_eq!(
            rs("fn f(a: bool) { if a {} else if a { if a {} } }"),
            1 + 1 + 2
        );
        assert_eq!(rs("fn f(a: bool) { if a {} else { if a {} } }"), 1 + 1 + 2);
    }

    #[test]
    fn conditions_are_walked_at_entry_level() {
        // Замикання в умові входить на рівень 1: `if` у ньому дає 2 (зовнішній `if` — 1).
        assert_eq!(
            rs("fn f() { if (|| if true { 1 } else { 2 })() == 1 {} }"),
            1 + 2 + 1
        );
        assert_eq!(
            rs("fn f() { for _ in (|| if true { 1 } else { 2 })() {} }"),
            1 + 2 + 1
        );
        assert_eq!(rs("fn f(a: bool) { while a { for _ in 0..1 {} } }"), 1 + 2);
    }

    #[test]
    fn match_counts_once_and_arm_bodies_nest() {
        assert_eq!(rs("fn f(a: u8) { match a { 0 => 1, _ => 2 }; }"), 1);
        assert_eq!(
            rs("fn f(a: u8) { match a { n if n > 1 => 1, _ => 2 }; }"),
            1
        );
        assert_eq!(
            rs("fn f(a: u8, b: bool) { match a { _ => if b {} } }"),
            1 + 2
        );
        // Guard і вираз вибору — вхідний рівень: замикання в них входить на рівень 1.
        assert_eq!(
            rs(
                "fn f(a: u8) { match a { n if (|| if true { 1 } else { 2 })() == n => 1, _ => 2 }; }"
            ),
            1 + 2 + 1
        );
        assert_eq!(
            rs("fn f() { match (|| if true { 1 } else { 2 })() { _ => 1 }; }"),
            1 + 2 + 1
        );
        // `match` у тілі гілки: 1, незалежно від рівня.
        assert_eq!(
            rs("fn f(a: u8) { match a { _ => match a { _ => 1 } }; }"),
            2
        );
    }

    #[test]
    fn let_else_initializer_is_entry_level_and_block_nests() {
        assert_eq!(
            rs("fn f() { let Some(_) = (|| if true { None } else { None })() else { return }; }"),
            1 + 2 + 1
        );
        assert_eq!(
            rs("fn f(a: Option<u8>, b: bool) { let Some(_) = a else { if b {} return }; }"),
            1 + 2
        );
    }

    #[test]
    fn only_labeled_jumps_count() {
        assert_eq!(rs("fn f() { loop { break; continue; } }"), 1);
        assert_eq!(rs("fn f() { 'a: loop { break 'a; } }"), 2);
        assert_eq!(rs("fn f() { 'a: loop { continue 'a; } }"), 2);
        assert_eq!(rs("fn f() { 'a: { break 'a 1; } }"), 1);
    }

    #[test]
    fn function_contexts_set_the_level() {
        // Функція чи метод рівня модуля, `impl` і трейта починають з 0.
        assert_eq!(rs("fn f(a: bool) { if a {} }"), 1);
        assert_eq!(rs("struct S; impl S { fn f(a: bool) { if a {} } }"), 1);
        assert_eq!(rs("trait T { fn f(a: bool) { if a {} } }"), 1);
        assert_eq!(rs("mod m { fn f(a: bool) { if a {} } }"), 1);
        // Локальний модуль починає з нуля навіть усередині гілки чи функції.
        assert_eq!(
            rs("fn f(a: bool) { if a { mod m { fn c(b: bool) { if b {} } } } }"),
            2
        );
        // Локальна функція чи замикання в тілі функції — на рівень глибше.
        assert_eq!(rs("fn f() { fn g(a: bool) { if a {} } }"), 2);
        assert_eq!(
            rs("fn f(a: bool) { let _ = || if a { 1 } else { 2 }; }"),
            2 + 1
        );
        assert_eq!(
            rs("fn f(a: bool) { if a { fn g(b: bool) { if b {} } } }"),
            1 + 3
        );
        // Метод `impl` усередині функції знову починає з 0.
        assert_eq!(rs("fn f() { impl S { fn g(a: bool) { if a {} } } }"), 1);
        // Замикання поза функцією починає з 0.
        assert_eq!(rs("static S: fn(bool) = |a| if a {};"), 1);
        // Рівень відновлюється після виходу.
        assert_eq!(
            rs("fn f(a: bool) { let _ = || if a { 1 } else { 2 }; if a {} }"),
            3 + 1
        );
    }

    #[test]
    fn named_initializers_restart_and_const_blocks_inherit() {
        assert_eq!(rs("const C: u8 = if true { 1 } else { 2 };"), 2);
        assert_eq!(
            rs("fn f(a: bool) { if a { const C: u8 = if true { 1 } else { 2 }; } }"),
            1 + 2
        );
        assert_eq!(rs("fn f(a: bool) { if a { static S: fn() = || {}; } }"), 1);
        assert_eq!(
            rs("struct S; impl S { const C: u8 = if true { 1 } else { 2 }; }"),
            2
        );
        // Блок `const` успадковує рівень.
        assert_eq!(rs("fn f(a: bool) { if a { const { if true {} } } }"), 1 + 2);
    }

    #[test]
    fn macros_attributes_and_types_are_zero() {
        assert_eq!(
            rs("fn f(a: bool) { assert!(if a { true } else { false }); }"),
            0
        );
        assert_eq!(rs("fn f(a: u8) { matches!(a, 1 if a > 0); }"), 0);
        assert_eq!(rs("macro_rules! m { () => { if a { 1 } else { 2 } }; }"), 0);
        assert_eq!(rs("#[doc = if_it_were()] fn f() {}"), 0);
        assert_eq!(
            rs("fn f() -> [u8; { if true { 1 } else { 2 } }] { [0] }"),
            0
        );
        assert_eq!(
            rs("fn f() { let _ = g::<{ if true { 1 } else { 2 } }>(); }"),
            0
        );
        assert_eq!(
            rs("#[cfg(test)] mod t { #[test] fn a() { if true {} } }"),
            1
        );
    }

    #[test]
    fn logical_sequences_count_first_operator_and_each_change() {
        let f = |e: &str| {
            rs(&format!(
                "fn f(a: bool, b: bool, c: bool, d: bool) {{ let _ = {e}; }}"
            ))
        };
        assert_eq!(f("a"), 0);
        assert_eq!(f("a && b"), 1);
        assert_eq!(f("a && b && c"), 1);
        assert_eq!(f("a || b && c"), 2);
        assert_eq!(f("a && b || c && d"), 3);
        assert_eq!(f("a && b || c"), 2);
        // Дужки прозорі: порядок запису зберігається.
        assert_eq!(f("a && (b && c)"), 1);
        assert_eq!(f("a && (b || c) && d"), 3);
        assert_eq!(f("(a || b) || c"), 1);
        assert_eq!(f("a & b | c"), 0);
        assert_eq!(f("a && (b & c)"), 1);
    }

    #[test]
    fn calls_negation_and_casts_delimit_sequences() {
        let f = |e: &str| {
            rs(&format!(
                "fn f(a: bool, b: bool, c: bool) {{ let _ = {e}; }}"
            ))
        };
        // Внутрішня послідовність має власний бал, а зовнішня зберігає останній оператор.
        assert_eq!(f("a && g(b || c) && c"), 1 + 1);
        assert_eq!(f("a && !(b || c) && c"), 1 + 1);
        assert_eq!(f("a && ((b || c) as u8 == 0) && c"), 1 + 1);
        assert_eq!(f("a || g(b || c) && c"), 1 + 1 + 1);
        assert_eq!(f("g(a && b) || g(a && b)"), 3);
        // Незалежні вирази: аргументи виклику, умова й тіло `if`.
        assert_eq!(f("g(a && b, c && a)"), 2);
        assert_eq!(
            rs("fn f(a: bool, b: bool) { if a && b { let _ = a && b; } }"),
            3
        );
        assert_eq!(
            rs("fn f(a: bool, b: Option<u8>) { if a && let Some(_) = b && a {} }"),
            1 + 1
        );
    }

    #[test]
    fn direct_recursion_forms() {
        assert_eq!(rs("fn f(n: u8) { f(n); f::<u8>(n); }"), 2);
        assert_eq!(rs("fn f(n: u8) { g(n); self::f(n); crate::f(n); }"), 0);
        assert_eq!(rs("fn f() { f(f()); }"), 2);
        let method = |body: &str| rs(&format!("struct S; impl S {{ fn m(&self) {{ {body} }} }}"));
        assert_eq!(method("self.m(); self.m::<u8>();"), 2);
        assert_eq!(method("Self::m(self); Self::m::<u8>(self);"), 2);
        // Просте ім'я, інший отримувач та інший метод у методі — не самовиклик.
        assert_eq!(method("m(); other.m(); self.n(); Self::n(self);"), 0);
        assert_eq!(method("self.field.m();"), 0);
        // Метод без отримувача: `self.name` неможливий, `Self::name` рахується.
        assert_eq!(rs("struct S; impl S { fn m() { Self::m(); } }"), 1);
        assert_eq!(rs("trait T { fn m(&self) { self.m(); } fn n(&self); }"), 1);
        assert_eq!(rs("fn r#walk() { walk(); r#walk(); }"), 2);
        assert_eq!(rs("fn walk() { r#walk(); }"), 1);
        assert_eq!(
            rs(
                "struct S; impl S { fn r#walk(&self) { self.walk(); Self::walk(self); self.r#walk(); } }"
            ),
            3
        );
        // У вільній функції форми методу не рахуються.
        assert_eq!(rs("fn f(s: S) { Self::f(); s.f(); }"), 0);
    }

    #[test]
    fn recursion_context_is_nearest_body_and_restores() {
        // Опосередкована рекурсія та виклик зовнішньої функції зі вкладених тіл — 0.
        assert_eq!(rs("fn a() { b(); } fn b() { a(); }"), 0);
        assert_eq!(rs("fn f() { fn g() { f(); } }"), 0);
        assert_eq!(rs("fn f() { let _ = || f(); }"), 0);
        // Самовиклик вкладеної функції рахується, а контекст зовнішньої відновлюється.
        assert_eq!(rs("fn f() { fn g() { g(); } f(); }"), 2);
        assert_eq!(rs("fn f() { let _ = || (); f(); }"), 1);
        assert_eq!(rs("fn f() { const C: u8 = f(); f(); }"), 1);
        // Блок `const` успадковує контекст.
        assert_eq!(rs("fn f() { const { f() }; }"), 1);
    }

    #[test]
    fn control_example_a_matches_corpus_value() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/rust-cyclomatic/example-a.rs");
        assert_eq!(score(&std::fs::read(path).unwrap()), Ok(7));
    }

    #[test]
    fn failures_have_distinct_reasons() {
        assert_eq!(score(b"fn f() {\xff}"), Err(ScoreError::InvalidUtf8));
        assert_eq!(score(b"fn async() {}"), Err(ScoreError::Syntax));
        assert_eq!(rs("fn gen() { become g(); }"), 0);
    }

    #[test]
    fn corpus_matches_expected_tsv() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-cognitive");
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
}
