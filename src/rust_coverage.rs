//! Межі рядків і підрахунок для методики `rust-coverage` 1: один допуск основного файла дає число
//! фізичних рядків (для перевірки номерів LCOV) і, для файла без `SF`, кількість різних рядків
//! першого написаного токена інструкцій. Макроси не розгортаються, `cfg` не обчислюється.

use std::collections::BTreeSet;

use proc_macro2::{Delimiter, Span, TokenTree};
use quote::ToTokens;
use syn::visit::{self, Visit};

use crate::rust_source;
use crate::ts_coverage::Lines;
use crate::ts_source::ScoreError;

/// Допускає файл спільним допуском Rust. Множину початків інструкцій обчислює лише тоді, коли
/// вона потрібна (файл без `SF`). Виконувати слід на потоці з `rust_source::on_worker`.
pub fn analyze(content: &[u8], with_statements: bool) -> Result<Lines, ScoreError> {
    rust_source::with_file(content, |parsed| Lines {
        physical: rust_source::line_starts(parsed.body).len() as u64,
        statement_lines: if with_statements {
            statement_lines(&parsed.file).len() as u64
        } else {
            0
        },
    })
}

/// Різні рядки (з одиниці) першого токена кожної інструкції кожного блока.
fn statement_lines(file: &syn::File) -> BTreeSet<usize> {
    let mut walker = Starts(BTreeSet::new());
    walker.visit_file(file);
    walker.0
}

struct Starts(BTreeSet<usize>);

/// Перший токен потоку, що не є зовнішнім атрибутом (`#[…]`). Невидима група розкривається.
fn first_written(tokens: proc_macro2::TokenStream) -> Option<Span> {
    let mut iter = tokens.into_iter().peekable();
    while let Some(tree) = iter.next() {
        match tree {
            TokenTree::Punct(p)
                if p.as_char() == '#'
                    && matches!(
                        iter.peek(),
                        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket
                    ) =>
            {
                iter.next();
            }
            TokenTree::Group(g) if g.delimiter() == Delimiter::None => {
                if let Some(span) = first_written(g.stream()) {
                    return Some(span);
                }
            }
            TokenTree::Group(g) => return Some(g.span_open()),
            TokenTree::Punct(p) => return Some(p.span()),
            TokenTree::Ident(i) => return Some(i.span()),
            TokenTree::Literal(l) => return Some(l.span()),
        }
    }
    None
}

/// Початок виразу. Діапазон із зовнішнім атрибутом syn друкує в синтетичних дужках без позиції,
/// тому беремо перший написаний токен самого діапазону.
fn expr_start(expr: &syn::Expr) -> Option<Span> {
    if let syn::Expr::Range(range) = expr
        && !range.attrs.is_empty()
    {
        return match &range.start {
            Some(start) => expr_start(start),
            None => first_written(range.limits.to_token_stream()),
        };
    }
    first_written(expr.to_token_stream())
}

impl Starts {
    fn mark(&mut self, span: Option<Span>) {
        if let Some(span) = span {
            self.0.insert(span.start().line);
        }
    }
}

impl<'ast> Visit<'ast> for Starts {
    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        // Елемент власного рядка не дає, але тіла його функцій обходяться нижче.
        match stmt {
            syn::Stmt::Local(local) => {
                self.mark(first_written(local.let_token.to_token_stream()));
            }
            syn::Stmt::Expr(expr, _) => self.mark(expr_start(expr)),
            syn::Stmt::Macro(mac) => self.mark(first_written(mac.mac.path.to_token_stream())),
            syn::Stmt::Item(_) => {}
        }
        visit::visit_stmt(self, stmt);
    }

    // Нульові області: вміст макросів, атрибути, позиції типів і константні аргументи.
    fn visit_macro(&mut self, _: &'ast syn::Macro) {}
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}
    fn visit_type(&mut self, _: &'ast syn::Type) {}
    fn visit_generic_argument(&mut self, _: &'ast syn::GenericArgument) {}
    fn visit_const_param(&mut self, _: &'ast syn::ConstParam) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::fragment_marked;

    // Виявляє зсув початку інструкції з першого токена на атрибут, тип чи вміст макроса навіть тоді,
    // коли кількість рядків збігається: порівнюється точна множина номерів.
    #[test]
    fn rust_statement_lines_match_expected_tsv() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-coverage");
        let table = std::fs::read_to_string(dir.join("expected.tsv")).unwrap();
        let mut rows = 0;
        for row in table.lines().skip(1) {
            let f: Vec<&str> = row.split('\t').collect();
            let Some(input) = f[2].strip_prefix('^') else {
                continue;
            };
            let source = match input.split_once('#') {
                None => std::fs::read_to_string(dir.join(input)).unwrap(),
                Some((file, name)) => fragment_marked(&dir, file, name, "//@ "),
            };
            let want: BTreeSet<usize> = f[6].split(',').map(|n| n.parse().unwrap()).collect();
            let got = rust_source::on_worker(|| {
                rust_source::with_file(source.as_bytes(), |parsed| statement_lines(&parsed.file))
            })
            .unwrap()
            .unwrap();
            assert_eq!(got, want, "{}", f[0]);
            rows += 1;
        }
        assert_eq!(rows, 17);
    }
}
