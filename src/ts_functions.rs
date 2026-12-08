//! Записи функцій TypeScript і TSX: імена, написані межі та параметри на одному дереві Oxc.
//!
//! Бали й структурна глибина (`nesting`) тут не рахуються: модуль лише визначає, які функції
//! мають окремий запис, і віддає їхні вузли (`Found::node`) для розподілу внесків.
#![allow(dead_code)]

use crate::function_metrics::{Draft, LineMap};
use crate::ts_source::{ScoreError, with_parsed};
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Token;
use oxc_span::{GetSpan, Span};
use oxc_syntax::scope::ScopeFlags;
use std::collections::HashMap;

/// Знайдена функція: її вузол (межі `Function` чи стрілки) і дані запису без балів.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub node: (u32, u32),
    pub draft: Draft,
}

/// Ім'я та зсув токена, з якого його взято.
type Name = Option<(String, u32)>;

/// Прив'язка, яку батьківський вузол задає функції-значенню.
struct Binding {
    name: Name,
    /// Початок оголошення для одиночного декларатора змінної.
    start: Option<u32>,
}

/// Знаходить функції з тілом у погоджених позиціях. Шлях лише обирає режим парсера.
pub fn find(path: &[u8], content: &[u8]) -> Result<Vec<Found>, ScoreError> {
    with_parsed(path, content, |text, program, tokens| {
        let mut finder = Finder {
            map: LineMap::new(text),
            tokens,
            bindings: HashMap::new(),
            members: HashMap::new(),
            out: Vec::new(),
        };
        finder.visit_program(program);
        finder.out
    })
}

struct Finder<'t> {
    map: LineMap<'t>,
    tokens: &'t [Token],
    bindings: HashMap<(u32, u32), Binding>,
    /// Методи, конструктори й аксесори: `Function` не має власного імені й початку.
    members: HashMap<(u32, u32), Binding>,
    out: Vec<Found>,
}

/// Знімає лише дужки, `as`, `satisfies`, постфіксний `!` і приведення `<T>`.
fn unwrap<'x, 'a>(mut e: &'x Expression<'a>) -> &'x Expression<'a> {
    loop {
        e = match e {
            Expression::ParenthesizedExpression(x) => &x.expression,
            Expression::TSAsExpression(x) => &x.expression,
            Expression::TSSatisfiesExpression(x) => &x.expression,
            Expression::TSNonNullExpression(x) => &x.expression,
            Expression::TSTypeAssertion(x) => &x.expression,
            _ => return e,
        };
    }
}

/// Межі функції з тілом, якщо вираз (після обгорток) є нею.
fn function_key(e: &Expression<'_>) -> Option<(u32, u32)> {
    match unwrap(e) {
        Expression::FunctionExpression(f) if f.body.is_some() => Some((f.span.start, f.span.end)),
        Expression::ArrowFunctionExpression(a) => Some((a.span.start, a.span.end)),
        _ => None,
    }
}

fn ident_name(id: &BindingIdentifier<'_>) -> Name {
    Some((id.name.to_string(), id.span.start))
}

fn pattern_name(p: &BindingPattern<'_>) -> Name {
    match p {
        BindingPattern::BindingIdentifier(id) => ident_name(id),
        _ => None,
    }
}

fn key_name(k: &PropertyKey<'_>) -> Name {
    match k {
        PropertyKey::StaticIdentifier(id) => Some((id.name.to_string(), id.span.start)),
        _ => None,
    }
}

/// Простий ідентифікатор цілі присвоєння (прозорі обгортки знято).
fn target_ident<'x, 'a>(t: &'x AssignmentTarget<'a>) -> Option<&'x IdentifierReference<'a>> {
    let expr = match t {
        AssignmentTarget::AssignmentTargetIdentifier(id) => return Some(id),
        AssignmentTarget::TSAsExpression(x) => &x.expression,
        AssignmentTarget::TSSatisfiesExpression(x) => &x.expression,
        AssignmentTarget::TSNonNullExpression(x) => &x.expression,
        AssignmentTarget::TSTypeAssertion(x) => &x.expression,
        _ => return None,
    };
    match unwrap(expr) {
        Expression::Identifier(id) => Some(id),
        _ => None,
    }
}

fn ref_name(id: &IdentifierReference<'_>) -> Name {
    Some((id.name.to_string(), id.span.start))
}

impl Finder<'_> {
    fn bind(&mut self, value: &Expression<'_>, name: Name, start: Option<u32>) {
        if let Some(key) = function_key(value) {
            self.bindings.insert(key, Binding { name, start });
        }
    }

    /// Зсув першого токена, що починається не раніше `from`.
    fn token_at_or_after(&self, from: u32) -> u32 {
        let i = self.tokens.partition_point(|t| t.start() < from);
        self.tokens.get(i).map_or(from, |t| t.start())
    }

    /// Початок сигнатури члена: після декораторів, разом із модифікаторами.
    fn member_start(&self, span: Span, decorators: &[Decorator<'_>]) -> u32 {
        match decorators.last() {
            Some(d) => self.token_at_or_after(d.span.end),
            None => span.start,
        }
    }

    fn push(
        &mut self,
        node: Span,
        name: Name,
        start: u32,
        params: &FormalParameters<'_>,
        body: Span,
    ) {
        let start_pos = self.map.pos(start as usize);
        let name_at = name
            .as_ref()
            .map_or(start_pos, |(_, at)| self.map.pos(*at as usize));
        let count = params.items.len() + usize::from(params.rest.is_some());
        let draft = Draft {
            name: name.map(|(n, _)| n),
            name_at,
            start: start_pos,
            body: self.map.body(body.start as usize, body.end as usize),
            nesting: 0,
            lines: self.map.lines(body.start as usize, body.end as usize),
            params: count as u32,
        };
        self.out.push(Found {
            node: (node.start, node.end),
            draft,
        });
    }

    fn member(&mut self, value: &Function<'_>, name: Name, start: u32) {
        if value.body.is_some() {
            self.members.insert(
                (value.span.start, value.span.end),
                Binding {
                    name,
                    start: Some(start),
                },
            );
        }
    }
}

impl<'a> Visit<'a> for Finder<'_> {
    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        if let Some(body) = &it.body {
            let key = (it.span.start, it.span.end);
            let own = it.id.as_ref().and_then(ident_name);
            let binding = self
                .members
                .remove(&key)
                .or_else(|| self.bindings.remove(&key));
            if own.is_some() || binding.is_some() {
                let (bound_name, bound_start) = match binding {
                    Some(b) => (b.name, b.start),
                    None => (None, None),
                };
                self.push(
                    it.span,
                    own.or(bound_name),
                    bound_start.unwrap_or(it.span.start),
                    &it.params,
                    body.span,
                );
            }
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        if let Some(b) = self.bindings.remove(&(it.span.start, it.span.end)) {
            let start = b.start.unwrap_or(it.span.start);
            self.push(it.span, b.name, start, &it.params, it.body.span());
        }
        walk::walk_arrow_function_expression(self, it);
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        let name = if it.kind == MethodDefinitionKind::Constructor {
            Some(("constructor".to_string(), it.key.span().start))
        } else {
            key_name(&it.key)
        };
        let start = self.member_start(it.span, &it.decorators);
        self.member(&it.value, name, start);
        walk::walk_method_definition(self, it);
    }

    fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
        if let Some(v) = &it.value {
            self.bind(v, key_name(&it.key), None);
        }
        walk::walk_property_definition(self, it);
    }

    fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
        if let Some(v) = &it.value {
            self.bind(v, key_name(&it.key), None);
        }
        walk::walk_accessor_property(self, it);
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        if it.method || it.kind != PropertyKind::Init {
            if let Expression::FunctionExpression(f) = &it.value {
                self.member(f, key_name(&it.key), it.span.start);
            }
        } else {
            self.bind(&it.value, key_name(&it.key), None);
        }
        walk::walk_object_property(self, it);
    }

    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        let single = it.declarations.len() == 1;
        for d in &it.declarations {
            if let Some(init) = &d.init {
                self.bind(init, pattern_name(&d.id), single.then_some(it.span.start));
            }
        }
        walk::walk_variable_declaration(self, it);
    }

    fn visit_assignment_pattern(&mut self, it: &AssignmentPattern<'a>) {
        self.bind(&it.right, pattern_name(&it.left), None);
        walk::walk_assignment_pattern(self, it);
    }

    fn visit_formal_parameter(&mut self, it: &FormalParameter<'a>) {
        if let Some(init) = &it.initializer {
            self.bind(init, pattern_name(&it.pattern), None);
        }
        walk::walk_formal_parameter(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        let ident = target_ident(&it.left);
        match it.operator {
            AssignmentOperator::Assign => {
                self.bind(&it.right, ident.and_then(ref_name), None);
            }
            AssignmentOperator::LogicalOr
            | AssignmentOperator::LogicalAnd
            | AssignmentOperator::LogicalNullish => {
                if let Some(id) = ident {
                    self.bind(&it.right, ref_name(id), None);
                }
            }
            _ => {}
        }
        walk::walk_assignment_expression(self, it);
    }

    fn visit_assignment_target_with_default(&mut self, it: &AssignmentTargetWithDefault<'a>) {
        let name = target_ident(&it.binding).and_then(ref_name);
        self.bind(&it.init, name, None);
        walk::walk_assignment_target_with_default(self, it);
    }

    fn visit_assignment_target_property_identifier(
        &mut self,
        it: &AssignmentTargetPropertyIdentifier<'a>,
    ) {
        if let Some(init) = &it.init {
            self.bind(init, ref_name(&it.binding), None);
        }
        walk::walk_assignment_target_property_identifier(self, it);
    }

    fn visit_export_default_declaration(&mut self, it: &ExportDefaultDeclaration<'a>) {
        match &it.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                if f.id.is_none() && f.body.is_some() {
                    self.bindings.insert(
                        (f.span.start, f.span.end),
                        Binding {
                            name: None,
                            start: None,
                        },
                    );
                }
            }
            other => {
                if let Some(e) = other.as_expression() {
                    self.bind(e, None, None);
                }
            }
        }
        walk::walk_export_default_declaration(self, it);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(path: &str, src: &str) -> Vec<String> {
        let mut found = find(path.as_bytes(), src.as_bytes()).unwrap();
        found.sort_by_key(|f| (f.draft.name_at, f.draft.start, f.draft.body.from));
        found
            .iter()
            .map(|f| {
                let d = &f.draft;
                format!(
                    "{}@{}:{} s{}:{} b{}:{}-{}:{} p{} l{}",
                    d.name.as_deref().unwrap_or("-"),
                    d.name_at.line,
                    d.name_at.col,
                    d.start.line,
                    d.start.col,
                    d.body.from.line,
                    d.body.from.col,
                    d.body.to.line,
                    d.body.to.col,
                    d.params,
                    d.lines
                )
            })
            .collect()
    }

    /// `name nameAt/start` для кожного запису; `-` — `null`.
    fn brief(path: &str, src: &str) -> Vec<String> {
        let mut found = find(path.as_bytes(), src.as_bytes()).unwrap();
        found.sort_by_key(|f| (f.draft.name_at, f.draft.start, f.draft.body.from));
        found
            .iter()
            .map(|f| {
                let d = &f.draft;
                format!(
                    "{}@{}:{}/{}:{}",
                    d.name.as_deref().unwrap_or("-"),
                    d.name_at.line,
                    d.name_at.col,
                    d.start.line,
                    d.start.col
                )
            })
            .collect()
    }

    #[test]
    fn control_example_has_editor_positions() {
        let src = "export function pick(items: Item[], limit?: number) {\n  const out = [];\n  for (const item of items) {\n    if (item.ok && item.size > 0) {\n      out.push(item);\n    }\n  }\n  return out.filter((x) => x.size < (limit ?? 10));\n}\nfunction isBig(x: Item) { return x.size > 100 ? 1 : 0; }\nif (flag) start();\n";
        assert_eq!(
            show("a.ts", src),
            [
                "pick@1:17 s1:8 b1:53-9:2 p2 l9",
                "isBig@10:10 s10:1 b10:25-10:57 p1 l1"
            ]
        );
    }

    #[test]
    fn binding_contexts_and_names() {
        let cases: [(&str, &[&str]); 22] = [
            ("function f() {}", &["f@1:10/1:1"]),
            ("export async function f() {}", &["f@1:23/1:8"]),
            ("export default function () {}", &["-@1:16/1:16"]),
            ("export default function g() {}", &["g@1:25/1:16"]),
            ("export default () => {};", &["-@1:16/1:16"]),
            ("const f = () => {};", &["f@1:7/1:1"]),
            ("export const f = () => {};", &["f@1:14/1:8"]),
            (
                "const a = () => {}, b = function () {};",
                &["a@1:7/1:11", "b@1:21/1:25"],
            ),
            ("const f = function g() {};", &["g@1:20/1:1"]),
            (
                "foo(function cb() {}, () => {}, function () {});",
                &["cb@1:14/1:5"],
            ),
            (
                "const o = { f: () => {}, s: function () {} };",
                &["f@1:13/1:16", "s@1:26/1:29"],
            ),
            (
                "const o = { m() {}, async *am() {}, get x() { return 1; } };",
                &["m@1:13/1:13", "am@1:28/1:21", "x@1:41/1:37"],
            ),
            (
                "const o = { ['c']: () => {}, 'l': () => {}, 1: () => {} };",
                &["-@1:20/1:20", "-@1:35/1:35", "-@1:48/1:48"],
            ),
            (
                "x = () => {}; o.p = () => {}; x += () => {};",
                &["x@1:1/1:5", "-@1:21/1:21"],
            ),
            (
                "x ??= () => {}; x ||= () => {}; x &&= () => {}; o.q ||= () => {}; o.r &&= () => {}; o.s ??= () => {};",
                &["x@1:1/1:7", "x@1:17/1:23", "x@1:33/1:39"],
            ),
            (
                "function d(cb = () => {}, { p = () => {} } = {}, [q = () => {}] = []) {}",
                &["d@1:10/1:1", "cb@1:12/1:17", "p@1:29/1:33", "q@1:51/1:55"],
            ),
            (
                "const { z = () => {} } = o; const { k: y = () => {} } = o;",
                &["z@1:9/1:13", "y@1:40/1:44"],
            ),
            (
                "[x2 = () => {}] = arr; ({ pp = () => {} } = o);",
                &["x2@1:2/1:7", "pp@1:27/1:32"],
            ),
            (
                "class A { fld = () => 1; static sf = async (a) => a; #p = () => 1; ['k'] = () => 1; accessor ac = () => 1; }",
                &[
                    "fld@1:11/1:17",
                    "sf@1:33/1:38",
                    "-@1:59/1:59",
                    "-@1:76/1:76",
                    "ac@1:94/1:99",
                ],
            ),
            (
                "const c = cond ? () => {} : () => {}; const d = [() => {}]; const e = wrap(() => {});",
                &[],
            ),
            (
                "declare function f(): void; function g(): void; [1].map((x) => x); foo(function () {});",
                &[],
            ),
            (
                "function f() { const h = () => {}; }",
                &["f@1:10/1:1", "h@1:22/1:16"],
            ),
        ];
        for (src, want) in cases {
            assert_eq!(brief("a.ts", src), want, "{src}");
        }
    }

    #[test]
    fn transparent_wrappers_keep_binding() {
        for init in [
            "(() => {})",
            "((() => {}))",
            "(() => {}) as T",
            "(() => {}) satisfies T",
            "(() => {})!",
            "<T>(() => {})",
            "((() => {}) as T)!",
        ] {
            let src = format!("const f = {init};");
            assert_eq!(brief("a.ts", &src), ["f@1:7/1:1"], "{src}");
            let src = format!("x = {init}; y = 1;");
            let got = brief("a.ts", &src);
            assert!(
                got.len() == 1 && got[0].starts_with("x@1:1/"),
                "{src}: {got:?}"
            );
        }
        // Приведення `<T>` у TSX не розбирається парсером, решта обгорток діє.
        assert_eq!(brief("a.tsx", "const f = (() => {}) as T;"), ["f@1:7/1:1"]);
        assert!(find(b"a.tsx", b"const f = <T>(() => {});").is_err());
        // Інстанціювання типу не входить до прозорих обгорток.
        assert_eq!(brief("a.ts", "const f = g<number>;"), Vec::<String>::new());
    }

    #[test]
    fn members_start_after_decorators_with_modifiers() {
        let src = "abstract class C {\n  @dec() @dec2\n  public static async m(this: C, a, ...r) {}\n  constructor(private x: number) {}\n  get g() { return 1; }\n  set g(v) {}\n  abstract ab(): void;\n  ov(): void;\n  ov(a?: number) {}\n  #p() {}\n  ['k']() {}\n  'lit'() {}\n  @dec() decorated = function () {};\n}\n";
        assert_eq!(
            show("a.ts", src),
            [
                "m@3:23 s3:3 b3:43-3:45 p2 l1",
                "constructor@4:3 s4:3 b4:34-4:36 p1 l1",
                "g@5:7 s5:3 b5:11-5:24 p0 l1",
                "g@6:7 s6:3 b6:12-6:14 p1 l1",
                "ov@9:3 s9:3 b9:18-9:20 p1 l1",
                "-@10:3 s10:3 b10:8-10:10 p0 l1",
                "-@11:3 s11:3 b11:11-11:13 p0 l1",
                "-@12:3 s12:3 b12:11-12:13 p0 l1",
                "decorated@13:10 s13:22 b13:34-13:36 p0 l1",
            ]
        );
    }

    #[test]
    fn arrow_bodies_and_param_counting() {
        assert_eq!(
            show(
                "a.ts",
                "const f = (a, { b }, [c], d = 1, ...r) => (a);\nconst g = async function (this: T, x) {\n};"
            ),
            ["f@1:7 s1:1 b1:43-1:46 p5 l1", "g@2:7 s2:1 b2:39-3:2 p1 l2"]
        );
    }

    #[test]
    fn tsx_functions_and_generics() {
        assert_eq!(
            show(
                "a.tsx",
                "const C = () => <div />;\nconst G = <T,>(x: T) => x;"
            ),
            ["C@1:7 s1:1 b1:17-1:24 p0 l1", "G@2:7 s2:1 b2:25-2:26 p1 l1"]
        );
    }

    #[test]
    fn declaration_files_and_syntax_errors() {
        assert!(
            brief(
                "a.d.ts",
                "declare function f(): void; declare class C { m(): void; }"
            )
            .is_empty()
        );
        assert_eq!(
            find(b"a.ts", b"function (").unwrap_err(),
            ScoreError::Syntax
        );
        assert_eq!(find(b"a.ts", b"\xff").unwrap_err(), ScoreError::InvalidUtf8);
    }
}
