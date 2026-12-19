//! Методика `ts-cyclomatic` версії 2: синтаксичний підрахунок для одного файла TypeScript
//! (кожна функція з тілом, гілка й логічний оператор дають `+1`).
//! Зміна правил підрахунку потребує нової версії.
//! Той самий обхід дає `js-cyclomatic` версії 1 для файлів JavaScript.

use crate::function_metrics::{Attribution, Ledger, Nodes};
use crate::ts_source::{ScoreError, with_program};
use oxc_ast::ast::{
    ArrowFunctionExpression, ConditionalExpression, DoWhileStatement, ForInStatement,
    ForOfStatement, ForStatement, Function, IfStatement, LogicalExpression, SwitchCase,
    WhileStatement,
};
use oxc_ast_visit::{Visit, walk};

/// Бал файла за його шляхом (лише для вибору режиму `.d.ts`) і сирим вмістом.
pub fn score(path: &[u8], content: &[u8]) -> Result<u64, ScoreError> {
    with_program(path, content, |program| {
        let mut counter = Counter {
            total: 0,
            owners: None,
        };
        counter.visit_program(program);
        counter.total
    })
}

/// Розподіляє ті самі прирости між власниками на вже розібраному дереві; бал файла
/// дорівнює сумі внесків усіх записів і `outside` в `ledger`.
pub fn distribute(program: &oxc_ast::ast::Program<'_>, nodes: &Nodes, ledger: &mut Ledger) {
    let mut counter = Counter {
        total: 0,
        owners: Some(Attribution::new(ledger, nodes)),
    };
    counter.visit_program(program);
}

/// Накопичений бал; код поза функціями не має базового значення.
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
}

impl<'a> Visit<'a> for Counter<'_> {
    /// Кожна функція з тілом дає `+1`; сигнатури й абстрактні методи без тіла нічого не дають.
    ///
    /// Метод, конструктор і аксесор — це `Function` у `MethodDefinition`, тому рахуються тут
    /// один раз.
    fn visit_function(&mut self, it: &Function<'a>, flags: oxc_syntax::scope::ScopeFlags) {
        // Власник перемикається до базового бала: параметри й тіло належать функції.
        let previous = self
            .owners
            .as_mut()
            .map(|o| o.enter((it.span.start, it.span.end)));
        if it.body.is_some() {
            self.bump();
        }
        walk::walk_function(self, it, flags);
        if let (Some(o), Some(p)) = (&mut self.owners, previous) {
            o.leave(p);
        }
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        let previous = self
            .owners
            .as_mut()
            .map(|o| o.enter((it.span.start, it.span.end)));
        self.bump();
        walk::walk_arrow_function_expression(self, it);
        if let (Some(o), Some(p)) = (&mut self.owners, previous) {
            o.leave(p);
        }
    }

    fn visit_if_statement(&mut self, it: &IfStatement<'a>) {
        self.bump();
        walk::walk_if_statement(self, it);
    }

    fn visit_conditional_expression(&mut self, it: &ConditionalExpression<'a>) {
        self.bump();
        walk::walk_conditional_expression(self, it);
    }

    fn visit_for_statement(&mut self, it: &ForStatement<'a>) {
        self.bump();
        walk::walk_for_statement(self, it);
    }

    fn visit_for_in_statement(&mut self, it: &ForInStatement<'a>) {
        self.bump();
        walk::walk_for_in_statement(self, it);
    }

    /// Покриває і `for await…of`.
    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        self.bump();
        walk::walk_for_of_statement(self, it);
    }

    fn visit_while_statement(&mut self, it: &WhileStatement<'a>) {
        self.bump();
        walk::walk_while_statement(self, it);
    }

    fn visit_do_while_statement(&mut self, it: &DoWhileStatement<'a>) {
        self.bump();
        walk::walk_do_while_statement(self, it);
    }

    /// Кожен `case` і `default` дає `+1` (це один вузол `SwitchCase`); сам `switch` нічого не дає.
    fn visit_switch_case(&mut self, it: &SwitchCase<'a>) {
        self.bump();
        walk::walk_switch_case(self, it);
    }

    /// Кожен `||`, `&&`, `??` дає `+1`: усі три оператори є лише в `LogicalExpression`.
    fn visit_logical_expression(&mut self, it: &LogicalExpression<'a>) {
        self.bump();
        walk::walk_logical_expression(self, it);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(src: &str) -> u64 {
        score(b"a.ts", src.as_bytes()).unwrap()
    }

    #[test]
    fn acceptance_examples() {
        assert_eq!(ts("function f() { return 1; }"), 1);
        assert_eq!(
            ts("function f(a) { if (a) { return 1; } else { return 2; } }"),
            2
        );
        assert_eq!(
            ts("function f(a, b) { if (a && b) { return 1; } return 2; }"),
            3
        );
        assert_eq!(score(b"a.d.ts", b"declare function f(): void;"), Ok(0));
        assert_eq!(ts("const x = a ? 1 : 2;"), 1);
        assert_eq!(ts("switch (a) { case 1: break; default: break; }"), 2);
    }

    #[test]
    fn zero_is_a_valid_score() {
        assert_eq!(ts(""), 0);
        assert_eq!(ts("const x = 1;"), 0);
    }

    #[test]
    fn function_forms_count_once_each() {
        assert_eq!(ts("function f() { function g() {} }"), 2);
        assert_eq!(ts("const f = function () {};"), 1);
        assert_eq!(ts("const f = () => 1; const g = () => { return 1; };"), 2);
        assert_eq!(
            ts(
                "class A { constructor() {} m() {} get x() { return 1; } set x(v) {} static s() {} }"
            ),
            5
        );
        assert_eq!(ts("const o = { m() {}, get x() { return 1; } };"), 2);
    }

    #[test]
    fn signatures_without_implementation_score_zero() {
        assert_eq!(ts("function f(): void; function f(a?: number) {}"), 1);
        assert_eq!(ts("abstract class A { abstract m(): void; n(): void; }"), 0);
        assert_eq!(ts("class A { m(): void; m(a?: number) {} }"), 1);
        assert_eq!(
            ts("declare function f(): void; interface I { m(): void; }"),
            0
        );
        assert_eq!(ts("declare class A { m(): void; }"), 0);
    }

    #[test]
    fn each_increment_adds_one() {
        assert_eq!(ts("if (a) {} else if (b) {}"), 2);
        assert_eq!(ts("for (;;) {}"), 1);
        assert_eq!(ts("for (const k in o) {}"), 1);
        assert_eq!(ts("for (const v of o) {}"), 1);
        assert_eq!(ts("async function f() { for await (const v of o) {} }"), 2);
        assert_eq!(ts("while (a) {}"), 1);
        assert_eq!(ts("do {} while (a);"), 1);
        assert_eq!(ts("const x = (a || b) ?? (c && d);"), 3);
        assert_eq!(ts("switch (a) { case 1: case 2: default: }"), 3);
    }

    #[test]
    fn non_incrementing_constructs_score_zero() {
        assert_eq!(ts("switch (a) {}"), 0);
        assert_eq!(ts("try { a(); } catch (e) { b(); } finally { c(); }"), 0);
        assert_eq!(ts("a?.b?.(); a ||= b; a &&= b; a ??= b;"), 0);
        assert_eq!(ts("if (a) {} else {}"), 1);
    }

    #[test]
    fn type_level_syntax_is_not_executable() {
        assert_eq!(ts("type T<A> = A extends string ? 1 : 2;"), 0);
        assert_eq!(
            ts("type U = (a: number) => void; interface I { f: () => void }"),
            0
        );
        assert_eq!(ts("function f(a = b ? 1 : 2) {}"), 2);
    }

    // Виявляє появу базового значення для коду поза функціями.
    #[test]
    fn code_outside_functions_has_no_base_score() {
        assert_eq!(ts("if (a && b) {}"), 2);
        assert_eq!(ts("namespace N { if (a) {} const x = b ?? c; }"), 2);
        assert_eq!(ts("class A { x = a ? 1 : 2; static { if (a) {} } }"), 2);
        assert_eq!(ts("class A { static x = () => 1; }"), 1);
    }

    #[test]
    fn nested_executable_expressions_are_counted() {
        assert_eq!(
            ts("function f(a) { return a ? (b ? 1 : 2) : g(c || d); }"),
            4
        );
    }

    #[test]
    fn bom_does_not_change_score() {
        let plain = "function f(a) { if (a) {} }";
        let bom = format!("\u{feff}{plain}");
        assert_eq!(score(b"a.ts", bom.as_bytes()), Ok(2));
        assert_eq!(ts(plain), 2);
    }

    #[test]
    fn failures_have_distinct_reasons() {
        let invalid = score(b"a.ts", b"const x = '\xff';").unwrap_err();
        assert_eq!(invalid, ScoreError::InvalidUtf8);
        let syntax = score(b"a.ts", b"function (").unwrap_err();
        assert_eq!(syntax, ScoreError::Syntax);
        assert_ne!(invalid.reason(), syntax.reason());
        // Тіло регулярного виразу розбирається лише за явного параметра.
        assert_eq!(
            score(b"a.ts", b"export const re = /(/;").unwrap_err(),
            ScoreError::Syntax
        );
    }

    #[test]
    fn recovered_tree_with_diagnostics_is_an_error() {
        // Парсер відновлюється після цієї помилки й будує дерево.
        assert_eq!(
            score(b"a.ts", b"let x = 1; let x = 2; if (a) {} const;"),
            Err(ScoreError::Syntax)
        );
        assert_eq!(
            score(
                b"a.ts",
                b"class A { constructor() {} constructor() {} } function f( {"
            ),
            Err(ScoreError::Syntax)
        );
    }

    #[test]
    fn corpus_matches_expected_tsv() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ts-cyclomatic");
        let table = std::fs::read_to_string(dir.join("expected.tsv")).unwrap();
        let mut rows = 0;
        for line in table.lines().skip(1) {
            let cols: Vec<&str> = line.split('\t').collect();
            let content = std::fs::read(dir.join(cols[0])).unwrap();
            let expected: u64 = cols[2].parse().unwrap();
            assert_eq!(
                score(cols[0].as_bytes(), &content),
                Ok(expected),
                "{}",
                cols[0]
            );
            rows += 1;
        }
        assert_eq!(rows, 2);
    }

    #[test]
    fn jsx_expressions_count_and_markup_does_not() {
        let view = "function View() {\n  const props = a || {};\n  return (\n    <>\n      <Box {...props}>\n        Перший\n\n        Другий\n        {/* п\n   п */}\n        {cond && <X/>}\n        {items.map(x => x.ok ? <A/> : <B/>)}\n      </Box>\n    </>\n  );\n}";
        assert_eq!(score(b"a.tsx", view.as_bytes()), Ok(5));
        assert_eq!(score(b"a.tsx", b"const x = <A b=\"1\">t</A>;"), Ok(0));
    }
}
