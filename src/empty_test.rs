//! Правило `empty-test`: спільні ідентифікатор і повідомлення та прив'язка мовних детекторів.
//! Детектор отримує вміст одного файла й повертає лише фізичні рядки; шлях, формат запису й
//! коди завершення належать рушію.

use crate::check::{DetectError, Detector, Lang, Rule};
use crate::empty_rust_test;
use crate::ts_source::{line_of, line_starts, with_parsed};
use oxc_ast::ast::{Argument, CallExpression, Expression};
use oxc_ast_visit::{Visit, walk};

pub const EMPTY_TEST: Rule = Rule {
    id: "empty-test",
    message: "тест порожній: напишіть перевірку в тілі тесту або видаліть його",
    detectors: &[
        (Lang::Rust, rust as Detector),
        (Lang::TypeScript, typescript as Detector),
        (Lang::JavaScript, typescript as Detector),
    ],
};

fn rust(source: &[u8], _key: &[u8]) -> Result<Vec<usize>, DetectError> {
    let text = std::str::from_utf8(source)
        .map_err(|e| DetectError::file(format!("вміст не є UTF-8: {e}")))?;
    empty_rust_test::find_empty_tests(text)
}

/// Будь-яка діагностика Oxc відхиляє файл (`with_parsed`); BOM знято до побудови карти рядків,
/// тож позиції лишаються фізичними.
fn typescript(source: &[u8], key: &[u8]) -> Result<Vec<usize>, DetectError> {
    with_parsed(key, source, |text, program, _| {
        let mut finder = Finder {
            starts: line_starts(text),
            lines: Vec::new(),
        };
        finder.visit_program(program);
        finder.lines
    })
    .map_err(|e| DetectError::file(e.reason()))
}

struct Finder {
    starts: Vec<usize>,
    lines: Vec<usize>,
}

fn is_empty_function(arg: Option<&Argument<'_>>) -> bool {
    let Some(expr) = arg.and_then(Argument::as_expression) else {
        return false;
    };
    match expr.without_parentheses() {
        // Тіло-вираз у Oxc 0.160 — окремий варіант `ArrowFunctionBody`, а не блок.
        Expression::ArrowFunctionExpression(f) => f
            .body
            .as_function_body()
            .is_some_and(|b| b.statements.is_empty() && b.directives.is_empty()),
        Expression::FunctionExpression(f) => f
            .body
            .as_ref()
            .is_some_and(|b| b.statements.is_empty() && b.directives.is_empty()),
        _ => false,
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let Expression::Identifier(id) = call.callee.without_parentheses()
            && (id.name == "it" || id.name == "test")
            && call
                .arguments
                .first()
                .and_then(Argument::as_expression)
                .is_some_and(|e| {
                    matches!(
                        e.without_parentheses(),
                        Expression::StringLiteral(_) | Expression::TemplateLiteral(_)
                    )
                })
            && is_empty_function(call.arguments.get(1))
        {
            self.lines
                .push(line_of(&self.starts, id.span.start as usize) + 1);
        }
        walk::walk_call_expression(self, call);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(src: &str) -> Vec<usize> {
        typescript(src.as_bytes(), b"a.ts").unwrap()
    }

    #[test]
    fn matches_direct_calls_with_all_four_conditions() {
        for src in [
            "it('a', () => {});",
            "test('a', () => {});",
            "it(`a`, () => {});",
            "it(`a${b}`, () => {});",
            "it('a', function () {});",
            "it('a', async () => {});",
            "it('a', async function named() {});",
            "it('a', (x, y: number) => { /* c */ // d\n });",
            "it('a', () => {}, 1000);",
            "(it)('a', () => {});",
            "it(('a'), () => {});",
            "it('a', (() => {}));",
            "it?.('a', () => {});",
            "it<T>('a', () => {});",
            "describe('d', () => { describe('e', () => { it('a', () => {}); }); });",
        ] {
            assert_eq!(lines(src), [1], "{src}");
        }
    }

    #[test]
    fn rejects_other_shapes() {
        for src in [
            "it.todo('a', () => {});",
            "it.skip('a', () => {});",
            "it.only('a', () => {});",
            "test.each([1])('a', () => {});",
            "a.it('a', () => {});",
            "xit('a', () => {});",
            "fit('a', () => {});",
            "it('a');",
            "it('a', 1);",
            "it('a', { timeout: 1 });",
            "it('a', () => undefined);",
            "it('a', () => ({}));",
            "it('a', () => { ; });",
            "it('a', () => { x(); });",
            "it('a', function () { return; });",
            "it('a', () => { 'use strict'; });",
            "it(tag`a`, () => {});",
            "it(a, () => {});",
            "it(1, () => {});",
            "it('a', (() => {}).bind(null));",
            "it();",
        ] {
            assert!(lines(src).is_empty(), "{src}");
        }
    }

    #[test]
    fn nested_and_repeated_calls_each_count() {
        assert_eq!(lines("it('a', () => {}); it('b', () => {});"), [1, 1]);
        assert_eq!(
            lines("it('a', () => {\n  it('b', () => {});\n  x();\n});"),
            [2]
        );
    }

    #[test]
    fn position_is_the_identifier_line_for_every_line_separator() {
        assert_eq!(lines("it(\n'a',\n() => {});"), [1]);
        assert_eq!(lines("(\n  it\n)('a', () => {});"), [2]);
        for sep in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
            assert_eq!(
                lines(&format!("x(){sep}it('a', () => {{}});")),
                [2],
                "{sep:?}"
            );
            assert_eq!(
                lines(&format!("{sep}{sep}test('a', () => {{}});")),
                [3],
                "{sep:?}"
            );
        }
    }

    #[test]
    fn bom_does_not_shift_lines() {
        assert_eq!(lines("\u{feff}\nit('a', () => {});"), [2]);
    }

    #[test]
    fn diagnostics_reject_the_file() {
        assert_eq!(
            typescript(b"it('a', () => {});\nlet x = ;", b"a.ts"),
            Err(DetectError::file("syntax-error"))
        );
        assert_eq!(
            typescript(b"\xff", b"a.ts"),
            Err(DetectError::file("invalid-utf8"))
        );
    }

    #[test]
    fn declaration_files_are_accepted() {
        assert!(typescript(b"declare function f(): void;\n", b"a.d.ts").is_ok());
    }

    fn tsx_lines(src: &str) -> Vec<usize> {
        typescript(src.as_bytes(), b"a.tsx").unwrap()
    }

    #[test]
    fn tsx_flags_only_the_empty_body_and_keeps_jsx_bodies() {
        let src =
            "it('a', () => {})\ntest('b', () => { render(<App/>); })\nit('c', () => <App/>)\n";
        assert_eq!(tsx_lines(src), [1]);
        assert_eq!(tsx_lines("it('a', () => {\n  // c\n});"), [1]);
        assert!(tsx_lines("it('a', () => { return <App/>; });").is_empty());
        assert_eq!(
            typescript(src.as_bytes(), b"a.ts"),
            Err(DetectError::file("syntax-error"))
        );
    }
    #[test]
    fn javascript_and_modular_typescript_modes_share_the_detector() {
        let src = b"it('a', () => {});\ntest(`b`, function () { /* c */ });\n";
        for key in [
            &b"a.js"[..],
            b"a.jsx",
            b"a.mjs",
            b"a.cjs",
            b"a.mts",
            b"a.cts",
        ] {
            assert_eq!(typescript(src, key), Ok(vec![1, 2]), "{key:?}");
        }
        for key in [&b"a.js"[..], b"a.jsx"] {
            let jsx = b"it('a', () => {});\ntest('b', () => { render(<App/>); });\nit('c', () => <App/>);\n";
            assert_eq!(typescript(jsx, key), Ok(vec![1]));
        }
    }

    #[test]
    fn javascript_rejects_typescript_syntax_and_mjs_cjs_have_no_jsx() {
        for key in [&b"a.js"[..], b"a.jsx", b"a.mjs", b"a.cjs"] {
            assert_eq!(
                typescript(b"it('a', () => {}); let x: number = 1;", key),
                Err(DetectError::file("syntax-error")),
                "{key:?}"
            );
        }
        for key in [&b"a.mjs"[..], b"a.cjs"] {
            assert_eq!(
                typescript(b"const a = <App/>;", key),
                Err(DetectError::file("syntax-error"))
            );
        }
        assert!(typescript(b"const a: number = 1; it('a', () => {});", b"a.mts").is_ok());
        assert!(typescript(b"declare const a: number;", b"a.d.cts").is_ok());
    }
}
