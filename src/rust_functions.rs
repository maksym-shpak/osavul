//! Записи функцій Rust: імена, написані межі, параметри й структурна глибина на допущеному
//! дереві `syn`. Запис має кожна написана `fn` з тілом; макроси не розгортаються, `cfg` не
//! обчислюється. Бали розподіляють чинні лічильники за вузлами записів (`node_key`).
//!
//! Функція в позиції, яку обидва лічильники пропускають (наприклад, довжина масиву в типі),
//! має запис з нульовими балами. Аналіз виконується на потоці з `rust_source::on_worker`.

use proc_macro2::LineColumn;
use syn::visit::{self, Visit};

use crate::function_metrics::{
    Described, Descriptor, Draft, Extent, FunctionRecord, Ledger, LineMap, Nodes, Scope, ScopeKind,
    Totals,
};
use crate::rust_source::{self, line_starts};
use crate::ts_source::ScoreError;
use quote::ToTokens;

/// Ключ вузла функції: позиція її токена `fn` у підготовленому тексті (рядок, символьна колонка).
pub fn node_key(sig: &syn::Signature) -> (u32, u32) {
    let at = sig.fn_token.span.start();
    (at.line as u32, at.column as u32)
}

pub fn analyze(content: &[u8]) -> Result<(Vec<FunctionRecord>, Totals), ScoreError> {
    run(content, true)
        .map(|(described, outside)| (described.into_iter().map(|d| d.record).collect(), outside))
}

/// Записи з метриками й внутрішніми описами власного тексту, у порядку `analyze`.
pub fn analyze_described(content: &[u8]) -> Result<(Vec<Described>, Totals), ScoreError> {
    run(content, true)
}

/// Лише описи у порядку `analyze`: історичним версіям складність не потрібна.
pub fn describe(content: &[u8]) -> Result<Vec<Descriptor>, ScoreError> {
    run(content, false).map(|(described, _)| described.into_iter().map(|d| d.descriptor).collect())
}

fn run(content: &[u8], metrics: bool) -> Result<(Vec<Described>, Totals), ScoreError> {
    rust_source::with_file(content, |parsed| {
        let mut collector = Collector {
            body: parsed.body,
            starts: line_starts(parsed.body),
            map: LineMap::new(parsed.body),
            found: Vec::new(),
            raw: Vec::new(),
            scopes: Vec::new(),
            owners: Vec::new(),
            next_owner: 0,
            current: None,
            level: 0,
            test_scope: false,
        };
        collector.visit_file(&parsed.file);
        let mut nested: Vec<Vec<(usize, usize)>> = vec![Vec::new(); collector.raw.len()];
        for raw in &collector.raw {
            if let Some(parent) = raw.parent {
                nested[parent].push(raw.decl);
            }
        }
        let mut nodes = Nodes::new();
        let mut ledger = Ledger::default();
        for (index, (key, draft)) in collector.found.into_iter().enumerate() {
            nodes.insert(key, index);
            let raw = &collector.raw[index];
            let (text, masked) = Extent {
                source: parsed.body,
                decl: raw.decl,
                name: Some(raw.name),
                nested: std::mem::take(&mut nested[index]),
            }
            .fragments();
            let descriptor = Descriptor {
                scope: raw.scope.clone(),
                owners: raw.owners.clone(),
                kind: raw.kind,
                name: draft.name.clone(),
                parent: raw.parent,
                text,
                masked,
            };
            ledger.register_described(draft, descriptor);
        }
        if metrics {
            crate::rust_cyclomatic::distribute(&parsed.file, &nodes, &mut ledger);
            crate::rust_cognitive::distribute(&parsed.file, &nodes, &mut ledger);
        }
        ledger.finish_described()
    })
}

/// `r#walk` і `walk` позначають те саме ім'я.
fn plain(i: &syn::Ident) -> String {
    let s = i.to_string();
    s.strip_prefix("r#").map_or(s.clone(), str::to_owned)
}

struct Collector<'a> {
    body: &'a str,
    starts: Vec<usize>,
    map: LineMap<'a>,
    found: Vec<((u32, u32), Draft)>,
    /// Описи записів у порядку `found`.
    raw: Vec<Raw>,
    scopes: Vec<Scope>,
    /// Екземпляр кожної області зі `scopes`: розрізняє гілки з однаковим ключем.
    owners: Vec<usize>,
    next_owner: usize,
    current: Option<usize>,
    level: u32,
    /// Прямий `#[cfg(test)]` діє на всю написану область, зокрема вкладені записи.
    test_scope: bool,
}

/// Опис запису до сортування: власники, вид і байтові межі в підготовленому тексті.
struct Raw {
    scope: Vec<Scope>,
    owners: Vec<usize>,
    kind: &'static str,
    decl: (usize, usize),
    name: (usize, usize),
    parent: Option<usize>,
}

/// Частини заголовка, які не належать `syn::Signature`: видимість і `default`.
#[derive(Default)]
struct Head {
    first: Option<proc_macro2::Span>,
    kind: &'static str,
}

fn first_span(tokens: &impl ToTokens) -> Option<proc_macro2::Span> {
    tokens
        .to_token_stream()
        .into_iter()
        .next()
        .map(|t| t.span())
}

fn named(kind: ScopeKind, name: String) -> Scope {
    Scope { kind, name }
}

/// Прямий атрибут без обчислення `cfg`: `#[test]` або рівно `#[cfg(test)]`.
fn is_test_attr(attr: &syn::Attribute) -> bool {
    attr.path().is_ident("test") && matches!(attr.meta, syn::Meta::Path(_))
}

fn is_cfg_test(attr: &syn::Attribute) -> bool {
    attr.path().is_ident("cfg")
        && attr
            .parse_args_with(|input: syn::parse::ParseStream| {
                let ident: syn::Ident = input.parse()?;
                let _ = input.parse::<Option<syn::Token![,]>>()?;
                Ok(ident)
            })
            .is_ok_and(|i| i == "test")
}

impl Collector<'_> {
    fn scoped(&mut self, attrs: &[syn::Attribute], walk: impl FnOnce(&mut Self)) {
        let saved = self.test_scope;
        self.test_scope |= attrs.iter().any(is_cfg_test);
        walk(self);
        self.test_scope = saved;
    }

    /// Байтовий зсув позиції `proc-macro2`; її колонка — у символах.
    fn offset(&self, at: LineColumn) -> usize {
        let line = self.starts[at.line - 1];
        let rest = &self.body[line..];
        line + rest
            .char_indices()
            .nth(at.column)
            .map_or(rest.len(), |(i, _)| i)
    }

    fn register(
        &mut self,
        attrs: &[syn::Attribute],
        head: &Head,
        sig: &syn::Signature,
        block: &syn::Block,
    ) -> usize {
        let first = sig
            .constness
            .map(|t| t.span)
            .or(sig.asyncness.map(|t| t.span))
            .or(match &sig.safety {
                syn::Safety::Safe(t) => Some(t.span),
                syn::Safety::Unsafe(t) => Some(t.span),
                syn::Safety::Default => None,
            })
            .or(sig.abi.as_ref().map(|a| a.extern_token.span))
            .unwrap_or(sig.fn_token.span);
        let name_at = self.map.pos(self.offset(sig.ident.span().start()));
        let start = self.map.pos(self.offset(first.start()));
        let from = self.offset(block.brace_token.span.open().start());
        let to = self.offset(block.brace_token.span.close().end());
        // `Receiver` охоплює всі форми `self`, зокрема `self: Box<Self>`.
        let params = sig
            .inputs
            .iter()
            .filter(|a| matches!(a, syn::FnArg::Typed(_)))
            .count() as u32;
        // Оголошення починається з першого належного токена: зовнішнього атрибута, видимості,
        // `default` або кваліфікатора. Звичайний коментар перед ним не належить оголошенню.
        let decl_start = attrs
            .iter()
            .filter(|a| matches!(a.style, syn::AttrStyle::Outer))
            .map(|a| a.pound_token.span)
            .chain(head.first)
            .chain([first])
            .map(|s| self.offset(s.start()))
            .min()
            .unwrap_or(from);
        let name_span = sig.ident.span();
        self.raw.push(Raw {
            scope: self.scopes.clone(),
            owners: self.owners.clone(),
            kind: head.kind,
            decl: (decl_start, to),
            name: (self.offset(name_span.start()), self.offset(name_span.end())),
            parent: self.current,
        });
        let draft = Draft {
            name: Some(plain(&sig.ident)),
            name_at,
            start,
            body: self.map.body(from, to),
            nesting: 0,
            lines: self.map.lines(from, to),
            params,
            test: self.test_scope || attrs.iter().any(is_test_attr),
        };
        self.found.push((node_key(sig), draft));
        self.found.len() - 1
    }

    /// Запис починає власний контекст із глибини 0; зовнішній максимум він не збільшує.
    fn function(
        &mut self,
        attrs: &[syn::Attribute],
        head: Head,
        sig: &syn::Signature,
        block: &syn::Block,
        walk: impl FnOnce(&mut Self),
    ) {
        self.scoped(attrs, |c| {
            c.function_in_scope(attrs, &head, sig, block, walk)
        });
    }

    fn function_in_scope(
        &mut self,
        attrs: &[syn::Attribute],
        head: &Head,
        sig: &syn::Signature,
        block: &syn::Block,
        walk: impl FnOnce(&mut Self),
    ) {
        let index = self.register(attrs, head, sig, block);
        let saved = (self.current, self.level);
        self.current = Some(index);
        self.level = 0;
        self.enter(named(ScopeKind::Function, plain(&sig.ident)));
        walk(self);
        self.leave();
        (self.current, self.level) = saved;
    }

    /// Область власника діє на час обходу його вмісту.
    fn owned(&mut self, scope: Scope, walk: impl FnOnce(&mut Self)) {
        self.enter(scope);
        walk(self);
        self.leave();
    }

    fn enter(&mut self, scope: Scope) {
        self.scopes.push(scope);
        self.owners.push(self.next_owner);
        self.next_owner += 1;
    }

    fn leave(&mut self) {
        self.owners.pop();
        self.scopes.pop();
    }

    fn reach(&mut self, level: u32) {
        if let Some(i) = self.current {
            let nesting = &mut self.found[i].1.nesting;
            *nesting = (*nesting).max(level);
        }
    }

    fn nest(&mut self, f: impl FnOnce(&mut Self)) {
        self.level += 1;
        self.reach(self.level);
        f(self);
        self.level -= 1;
    }

    fn local(&mut self, i: &syn::Local) {
        let Some(init) = i.init.as_ref().filter(|init| init.diverge.is_some()) else {
            return visit::visit_local(self, i);
        };
        self.nest(|c| {
            c.visit_pat(&i.pat);
            c.visit_expr(&init.expr);
            if let Some((_, diverge)) = &init.diverge {
                c.visit_expr(diverge);
            }
        });
    }

    /// `else if` лишається на рівні свого `if`. Кожна гілка відкриває безіменну область, ключ якої —
    /// роль і токени умови: порядковий номер ланки не бере участі, тож вставлена гілка не міняє
    /// ідентичності збережених. Однакові ключі розпізнаються як колізія за екземплярами.
    fn chain(&mut self, it: &syn::ExprIf) {
        self.reach(self.level + 1);
        self.level += 1;
        self.visit_expr(&it.cond);
        let then = named(
            ScopeKind::Branch,
            format!("then|{}", it.cond.to_token_stream()),
        );
        self.owned(then, |c| c.visit_block(&it.then_branch));
        match it.else_branch.as_ref().map(|(_, e)| &**e) {
            Some(syn::Expr::If(next)) => {
                self.level -= 1;
                self.chain(next);
                self.level += 1;
            }
            Some(other) => {
                let scope = named(
                    ScopeKind::Branch,
                    format!("else|{}", it.cond.to_token_stream()),
                );
                self.owned(scope, |c| c.visit_expr(other));
            }
            None => {}
        }
        self.level -= 1;
    }
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_item_fn(&mut self, i: &'ast syn::ItemFn) {
        let head = Head {
            first: first_span(&i.vis).or(first_span(&i.modifiers.defaultness)),
            kind: "fn",
        };
        self.function(&i.attrs, head, &i.sig, &i.block, |c| {
            visit::visit_item_fn(c, i)
        });
    }

    fn visit_file(&mut self, i: &'ast syn::File) {
        self.scoped(&i.attrs, |c| visit::visit_file(c, i));
    }

    fn visit_item_mod(&mut self, i: &'ast syn::ItemMod) {
        let scope = named(ScopeKind::Module, plain(&i.ident));
        self.scoped(&i.attrs, |c| {
            c.owned(scope, |c| visit::visit_item_mod(c, i))
        });
    }

    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        // Область імені — написані токени трейту й типу, а не вирішені шляхи.
        let ty = i.self_ty.to_token_stream().to_string();
        let name = match &i.trait_ {
            Some((path, _)) => format!(
                "{}{} for {ty}",
                if i.modifiers.polarity.is_some() {
                    "!"
                } else {
                    ""
                },
                path.to_token_stream()
            ),
            None => ty,
        };
        let scope = named(ScopeKind::Impl, name);
        self.scoped(&i.attrs, |c| {
            c.owned(scope, |c| visit::visit_item_impl(c, i))
        });
    }

    fn visit_item_trait(&mut self, i: &'ast syn::ItemTrait) {
        let scope = named(ScopeKind::Trait, plain(&i.ident));
        self.scoped(&i.attrs, |c| {
            c.owned(scope, |c| visit::visit_item_trait(c, i))
        });
    }

    fn visit_item_const(&mut self, i: &'ast syn::ItemConst) {
        let scope = named(ScopeKind::Item, format!("const {}", plain(&i.ident)));
        self.scoped(&i.attrs, |c| {
            c.owned(scope, |c| visit::visit_item_const(c, i))
        });
    }

    fn visit_item_static(&mut self, i: &'ast syn::ItemStatic) {
        let scope = named(ScopeKind::Item, format!("static {}", plain(&i.ident)));
        self.scoped(&i.attrs, |c| {
            c.owned(scope, |c| visit::visit_item_static(c, i))
        });
    }

    fn visit_local(&mut self, i: &'ast syn::Local) {
        self.scoped(&i.attrs, |c| c.local(i));
    }

    fn visit_expr_block(&mut self, i: &'ast syn::ExprBlock) {
        self.scoped(&i.attrs, |c| visit::visit_expr_block(c, i));
    }

    fn visit_expr_closure(&mut self, i: &'ast syn::ExprClosure) {
        self.scoped(&i.attrs, |c| visit::visit_expr_closure(c, i));
    }

    fn visit_arm(&mut self, i: &'ast syn::Arm) {
        self.scoped(&i.attrs, |c| visit::visit_arm(c, i));
    }

    fn visit_impl_item_const(&mut self, i: &'ast syn::ImplItemConst) {
        let scope = named(ScopeKind::Item, format!("const {}", plain(&i.ident)));
        self.scoped(&i.attrs, |c| {
            c.owned(scope, |c| visit::visit_impl_item_const(c, i))
        });
    }

    fn visit_trait_item_const(&mut self, i: &'ast syn::TraitItemConst) {
        let scope = named(ScopeKind::Item, format!("const {}", plain(&i.ident)));
        self.scoped(&i.attrs, |c| {
            c.owned(scope, |c| visit::visit_trait_item_const(c, i))
        });
    }

    fn visit_expr_unsafe(&mut self, i: &'ast syn::ExprUnsafe) {
        self.scoped(&i.attrs, |c| visit::visit_expr_unsafe(c, i));
    }

    fn visit_impl_item_fn(&mut self, i: &'ast syn::ImplItemFn) {
        let head = Head {
            first: first_span(&i.vis).or(first_span(&i.modifiers.defaultness)),
            kind: "method",
        };
        self.function(&i.attrs, head, &i.sig, &i.block, |c| {
            visit::visit_impl_item_fn(c, i)
        });
    }

    fn visit_trait_item_fn(&mut self, i: &'ast syn::TraitItemFn) {
        match &i.default {
            Some(block) => {
                let head = Head {
                    first: None,
                    kind: "trait-fn",
                };
                self.function(&i.attrs, head, &i.sig, block, |c| {
                    visit::visit_trait_item_fn(c, i)
                })
            }
            None => visit::visit_trait_item_fn(self, i),
        }
    }

    fn visit_expr_if(&mut self, i: &'ast syn::ExprIf) {
        self.chain(i);
    }

    fn visit_expr_while(&mut self, i: &'ast syn::ExprWhile) {
        self.nest(|c| {
            c.visit_expr(&i.cond);
            c.visit_block(&i.body);
        });
    }

    fn visit_expr_for_loop(&mut self, i: &'ast syn::ExprForLoop) {
        self.nest(|c| {
            c.visit_pat(&i.pat);
            c.visit_expr(&i.expr);
            c.visit_block(&i.body);
        });
    }

    fn visit_expr_loop(&mut self, i: &'ast syn::ExprLoop) {
        self.nest(|c| c.visit_block(&i.body));
    }

    fn visit_expr_match(&mut self, i: &'ast syn::ExprMatch) {
        self.scoped(&i.attrs, |c| {
            c.nest(|c| {
                c.visit_expr(&i.expr);
                i.arms.iter().for_each(|arm| c.visit_arm(arm));
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::function_metrics::Pos;

    fn run(src: &str) -> (Vec<FunctionRecord>, Totals) {
        analyze(src.as_bytes()).unwrap()
    }

    fn p(line: u32, col: u32) -> Pos {
        Pos { line, col }
    }

    /// `(ім'я, cyclomatic, cognitive, nesting)` у порядку `nameAt`.
    fn rows(src: &str) -> Vec<(String, u64, u64, u32)> {
        run(src)
            .0
            .iter()
            .map(|r| {
                (
                    r.draft.name.clone().unwrap(),
                    r.cyclomatic,
                    r.cognitive,
                    r.draft.nesting,
                )
            })
            .collect()
    }

    fn row(name: &str, cyc: u64, cog: u64, nesting: u32) -> (String, u64, u64, u32) {
        (name.to_string(), cyc, cog, nesting)
    }

    #[test]
    fn records_follow_written_functions_with_bodies() {
        let src = "fn free() { fn inner() {} let _c = || {}; }\n\
                   struct S;\n\
                   impl S { fn method(&self) {} }\n\
                   trait T { fn bare(); fn with_body() {} }\n\
                   extern \"C\" { fn foreign(); }";
        let names: Vec<_> = rows(src).into_iter().map(|r| r.0).collect();
        assert_eq!(names, ["free", "inner", "method", "with_body"]);
        // Замикання дає бал власникові, а не окремий запис.
        assert_eq!(rows(src)[0], row("free", 2, 0, 0));
    }

    fn flags(src: &str) -> Vec<(String, bool)> {
        run(src)
            .0
            .iter()
            .map(|r| (r.draft.name.clone().unwrap(), r.draft.test))
            .collect()
    }

    fn flag(name: &str, test: bool) -> (String, bool) {
        (name.to_string(), test)
    }

    #[test]
    fn test_origin_follows_direct_attributes_and_written_scope() {
        let src = "#[test]\nfn own() { fn inner() {} }\n\
                   #[tokio::test]\nfn framework() {}\n\
                   #[cfg(all(test, unix))]\nfn composed() {}\n\
                   #[cfg(test)]\nmod m { fn in_mod() { fn deep() {} } }\n\
                   fn after_mod() {}\n\
                   #[cfg(test)]\nimpl S { fn in_impl(&self) {} }\n\
                   #[cfg(test)]\ntrait T { fn in_trait() {} }\n\
                   struct S;\n\
                   impl S { #[cfg(test)] fn method(&self) {} fn plain(&self) {} }\n\
                   #[cfg(test)]\nfn outer() { fn nested() {} }\n\
                   fn host() { #[cfg(test)] { fn in_block() {} } fn sibling() {} }\n\
                   fn choose(x: u8) { match x { #[cfg(test)] 1 => { fn arm_helper() {} } _ => { fn plain_arm() {} } } }\n\
                   struct K;\n\
                   impl K { #[cfg(test)] const C: u8 = { fn assoc_helper() {} 1 }; const D: u8 = { fn plain_const() {} 1 }; }\n\
                   #[cfg(test,)]\nfn with_comma() {}\n\
                   fn ordinary() {}\n";
        assert_eq!(
            flags(src),
            [
                flag("own", true),
                flag("inner", false),
                flag("framework", false),
                flag("composed", false),
                flag("in_mod", true),
                flag("deep", true),
                flag("after_mod", false),
                flag("in_impl", true),
                flag("in_trait", true),
                flag("method", true),
                flag("plain", false),
                flag("outer", true),
                flag("nested", true),
                flag("host", false),
                flag("in_block", true),
                flag("sibling", false),
                flag("choose", false),
                flag("arm_helper", true),
                flag("plain_arm", false),
                flag("assoc_helper", true),
                flag("plain_const", false),
                flag("with_comma", true),
                flag("ordinary", false),
            ]
        );
        assert_eq!(
            flags("#![cfg(test)]\nfn a() {}\nmod m { fn b() {} }"),
            [flag("a", true), flag("b", true)]
        );
    }

    fn described(src: &str) -> Vec<Described> {
        analyze_described(src.as_bytes()).unwrap().0
    }

    fn joined(d: &Descriptor) -> String {
        use crate::function_metrics::Fragment;
        d.text
            .iter()
            .map(|f| match f {
                Fragment::Text(t) => t.clone(),
                Fragment::Nested => "<N>".into(),
                Fragment::Name => "<name>".into(),
            })
            .collect()
    }

    #[test]
    fn descriptors_stay_with_their_records_and_parents_follow_sorting() {
        let src = "fn outer() { fn inner() { 1; } }\nfn z() { if true {} }";
        let got = described(src);
        let names: Vec<_> = got
            .iter()
            .map(|d| d.record.draft.name.clone().unwrap())
            .collect();
        assert_eq!(names, ["outer", "inner", "z"]);
        assert_eq!(got[0].descriptor.parent, None);
        assert_eq!(got[1].descriptor.parent, Some(0));
        assert_eq!(got[2].record.cyclomatic, 2);
        assert_eq!(joined(&got[2].descriptor), "fn z() { if true {} }");
        // Описи без метрик збігаються з описами того самого аналізу.
        let only: Vec<_> = describe(src.as_bytes()).unwrap();
        let same: Vec<_> = got.into_iter().map(|d| d.descriptor).collect();
        assert_eq!(only, same);
    }

    #[test]
    fn owner_text_covers_attributes_visibility_and_ignores_leading_trivia() {
        let a = "// note\n\n#[inline]\n/// doc\npub(crate) async fn f(x: u8) { 1 }\n";
        let b = "const X: u8 = 1;\n\n\n    // other\n#[inline]\n/// doc\npub(crate) async fn f(x: u8) { 1 }\n";
        let (da, db) = (described(a), described(b));
        assert_eq!(da[0].descriptor.text, db[0].descriptor.text);
        assert_eq!(
            joined(&da[0].descriptor),
            "#[inline]\n/// doc\npub(crate) async fn f(x: u8) { 1 }"
        );
        let changed = |from: &str, to: &str| {
            let edited = a.replace(from, to);
            assert_ne!(edited, a);
            described(&edited)[0].descriptor.text != da[0].descriptor.text
        };
        for (from, to) in [
            ("#[inline]", "#[inline(always)]"),
            ("pub(crate)", "pub"),
            ("x: u8", "x: u16"),
            ("{ 1 }", "{ 1 } "),
            ("{ 1 }", "{\n  1\n}"),
            ("{ 1 }", "{ /* c */ 1 }"),
            ("/// doc", "/// docs"),
        ] {
            // Пробіл після `}` лежить поза межами, решта правок — усередині.
            assert_eq!(changed(from, to), to != "{ 1 } ", "{from} -> {to}");
        }
    }

    #[test]
    fn offsets_after_multibyte_text_address_the_same_bytes() {
        let a = "const S: &str = \"\u{1F600}\u{44f}\";\nfn f() { \"\u{e9}\"; }";
        let b = "const S: &str = \"\u{1F600}\u{44f}\u{44f}\";\n\nfn f() { \"\u{e9}\"; }";
        assert_eq!(
            described(a)[0].descriptor.text,
            described(b)[0].descriptor.text
        );
        assert_eq!(
            joined(&described(a)[0].descriptor),
            "fn f() { \"\u{e9}\"; }"
        );
    }

    #[test]
    fn same_method_name_in_different_impls_gets_different_scopes() {
        let src = "impl A { fn run(&self) {} }\nimpl Tr for B { fn run(&self) {} }\n\
                   mod m { trait T { fn run() {} } }\nimpl !Tr for C { fn run(&self) {} }";
        let scopes: Vec<_> = described(src)
            .iter()
            .map(|d| {
                let s = &d.descriptor.scope;
                (
                    s.iter()
                        .map(|s| (s.kind, s.name.clone()))
                        .collect::<Vec<_>>(),
                    d.descriptor.kind,
                )
            })
            .collect();
        use crate::function_metrics::ScopeKind::*;
        assert_eq!(scopes[0], (vec![(Impl, "A".to_string())], "method"));
        assert_eq!(scopes[1], (vec![(Impl, "Tr for B".to_string())], "method"));
        assert_eq!(
            scopes[2],
            (
                vec![(Module, "m".to_string()), (Trait, "T".to_string())],
                "trait-fn"
            )
        );
        assert_eq!(scopes[3], (vec![(Impl, "!Tr for C".to_string())], "method"));
    }

    #[test]
    fn nested_fn_is_a_marker_in_its_owner_and_closure_is_not() {
        let src = "fn f() { fn g() { 1; } let c = || { 2; }; }";
        let got = described(src);
        assert_eq!(
            joined(&got[0].descriptor),
            "fn f() { <N> let c = || { 2; }; }"
        );
        assert_eq!(joined(&got[1].descriptor), "fn g() { 1; }");
        assert_eq!(got[1].descriptor.scope.len(), 1);
        let edited = described("fn f() { fn g() { 3; } let c = || { 2; }; }");
        assert_eq!(edited[0].descriptor.text, got[0].descriptor.text);
        assert_ne!(edited[1].descriptor.text, got[1].descriptor.text);
        let closure = described("fn f() { fn g() { 1; } let c = || { 9; }; }");
        assert_ne!(closure[0].descriptor.text, got[0].descriptor.text);
        // Додавання вкладеного запису змінює текст власника.
        let added = described("fn f() { fn g() { 1; } fn h() {} let c = || { 2; }; }");
        assert_ne!(added[0].descriptor.text, got[0].descriptor.text);
    }

    #[test]
    fn masked_text_hides_only_the_name() {
        let a = described("fn old_name(a: u8) { a }");
        let b = described("fn new_name(a: u8) { a }");
        assert_ne!(a[0].descriptor.text, b[0].descriptor.text);
        assert_eq!(a[0].descriptor.masked, b[0].descriptor.masked);
        let raw = described("fn r#loop() {}");
        assert_eq!(raw[0].descriptor.name.as_deref(), Some("loop"));
        assert_eq!(joined(&raw[0].descriptor), "fn r#loop() {}");
    }

    #[test]
    fn local_functions_in_named_constants_get_distinct_owners() {
        let src = "const A: u8 = { const fn run() -> u8 { 1 } run() };\nconst B: u8 = { const fn run() -> u8 { 1 } run() };\n";
        let got = described(src);
        assert_eq!(got.len(), 2);
        assert_ne!(got[0].descriptor.scope, got[1].descriptor.scope);
    }

    #[test]
    fn descriptors_cover_test_and_zero_score_records() {
        let got = described("#[test]\nfn t() {}\nfn z() {}");
        assert_eq!(got.len(), 2);
        assert!(got[0].record.draft.test);
        assert_eq!(got[1].record.cognitive, 0);
    }

    #[test]
    fn function_in_position_skipped_by_counters_has_zero_scores() {
        let src = "fn f() -> [u8; { fn g() { if true {} } 1 }] { [0] }";
        assert_eq!(rows(src), [row("f", 1, 0, 0), row("g", 0, 0, 1)]);
        assert_eq!(run(src).1, Totals::default());
    }

    #[test]
    fn raw_name_and_signature_after_shebang() {
        let src = "#!/usr/bin/env x\nimpl S {\n    #[inline]\n    pub async unsafe fn r#loop(&self, a: u8) {\n        let _ = 1;\n    }\n}\n";
        let (records, _) = run(src);
        let d = &records[0].draft;
        assert_eq!(d.name.as_deref(), Some("loop"));
        assert_eq!(d.name_at, p(4, 25));
        assert_eq!(d.start, p(4, 9));
        assert_eq!((d.body.from, d.body.to), (p(4, 46), p(6, 6)));
        assert_eq!((d.lines, d.params), (3, 1));
    }

    #[test]
    fn qualifiers_start_the_signature_and_columns_are_utf16() {
        let src = "\u{feff}pub(crate) const fn a() {}\nfn /*\u{1F600}*/ b() {}\n";
        let (records, _) = run(src);
        assert_eq!(records[0].draft.start, p(1, 12));
        assert_eq!(records[0].draft.name_at, p(1, 21));
        assert_eq!(records[1].draft.start, p(2, 1));
        assert_eq!(records[1].draft.name_at, p(2, 11));
        assert_eq!(records[1].draft.body.to, p(2, 17));
        assert_eq!(records[1].draft.lines, 1);
    }

    #[test]
    fn params_skip_every_receiver_form() {
        let src = "impl S { fn a(self, x: u8) {} fn b(mut self: Box<Self>) {} \
                   fn c(&mut self, (p, q): (u8, u8), z: u8) {} fn d(&'a self) {} fn e() {} }";
        let params: Vec<_> = run(src).0.iter().map(|r| r.draft.params).collect();
        assert_eq!(params, [1, 0, 2, 0, 0]);
    }

    #[test]
    fn nesting_follows_own_control_flow() {
        let cases = [
            ("fn f(a: bool) { if a {} else if a {} else {} }", 1),
            ("fn f(a: bool) { if a {} else if a { if a {} } }", 2),
            ("fn f(a: bool) { if a {} else { if a {} } }", 2),
            ("fn f(a: u8) { loop { match a { _ => {} } } }", 2),
            ("fn f(a: bool) { while a { for _ in 0..1 {} } }", 2),
            (
                "fn f(a: Option<u8>) { let Some(_) = a else { return }; }",
                1,
            ),
            (
                "fn f(a: Option<u8>, b: bool) { let Some(_) = a else { if b {} return }; }",
                2,
            ),
            // Замикання глибину не скидає.
            (
                "fn f(a: bool, b: bool) { if a { let _c = || { if b {} }; } }",
                2,
            ),
            ("fn f(a: bool) { if if a { a } else { a } {} }", 2),
            (
                "fn f(a: bool) { for _ in if a { 0..1 } else { 0..2 } {} }",
                2,
            ),
            ("fn f() { let _x = 1; }", 0),
        ];
        for (src, nesting) in cases {
            assert_eq!(rows(src)[0].3, nesting, "{src}");
        }
    }

    #[test]
    fn nested_function_starts_at_zero_and_keeps_outer_maximum() {
        let src = "fn f(a: bool) { if a { fn g(b: bool) { if b { if b {} } } } }";
        let got = rows(src);
        // `g` стоїть усередині `if` (рівень 1): її `if` дає 1 + 2, вкладений — 1 + 3, а глибина власна.
        assert_eq!(got, [row("f", 2, 1, 1), row("g", 3, 7, 2)]);
    }

    #[test]
    fn direct_self_call_belongs_to_its_record() {
        let src = "fn fact(n: u32) -> u32 { if n < 2 { 1 } else { n * fact(n - 1) } }\n\
                   struct S;\n\
                   impl S { fn m(&self, a: bool) { if a { self.m(false) } } }";
        assert_eq!(rows(src), [row("fact", 2, 3, 1), row("m", 2, 2, 1)]);
    }

    #[test]
    fn closure_keeps_its_cognitive_weight_for_the_owner() {
        let src = "fn f(a: bool) { let _c = |x: bool| { if x {} }; }\n\
                   static S: fn() = || { if true {} };";
        let (records, outside) = run(src);
        assert_eq!(records.len(), 1);
        // Замикання входить на рівень 1: його `if` дає 1 + 1.
        assert_eq!((records[0].cyclomatic, records[0].cognitive), (3, 2));
        assert_eq!(
            outside,
            Totals {
                cyclomatic: 2,
                cognitive: 1
            }
        );
    }

    #[test]
    fn sums_match_file_scores_on_corpora() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut files = 0;
        for corpus in ["rust-cyclomatic", "rust-cognitive"] {
            for entry in std::fs::read_dir(root.join(corpus)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                let content = std::fs::read(&path).unwrap();
                let (records, outside) = analyze(&content).unwrap();
                let cyc = records.iter().map(|r| r.cyclomatic).sum::<u64>() + outside.cyclomatic;
                let cog = records.iter().map(|r| r.cognitive).sum::<u64>() + outside.cognitive;
                assert_eq!(
                    Ok(cyc),
                    crate::rust_cyclomatic::score(&content),
                    "{}",
                    path.display()
                );
                assert_eq!(
                    Ok(cog),
                    crate::rust_cognitive::score(&content),
                    "{}",
                    path.display()
                );
                files += 1;
            }
        }
        assert!(files > 0);
    }
}
