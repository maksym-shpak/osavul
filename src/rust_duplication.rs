//! Методика `rust-duplication` версії 1: рядки токенів написаного лексичного потоку допущеного
//! файла Rust для пошуку точних повторів. Пошук груп спільний із `ts_duplication`. Зміна правил
//! токенізації потребує нової версії.

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};

use crate::rust_source::{self, is_doc_comment, line_starts};
use crate::ts_duplication::{Prepared, Row, collapse_runs};
use crate::ts_source::ScoreError;

/// Спільний ключ рядкових і символьних літералів. Не може збігтися з жодним написаним токеном
/// (ідентифікатор `LITERAL` лишається дослівним).
const LITERAL: &str = "\u{0}literal";

/// Складені знаки; з суміжних знаків береться найдовший.
const OPS3: [&str; 4] = ["<<=", ">>=", "...", "..="];
const OPS2: [&str; 21] = [
    "::", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "^=", "&=",
    "|=", "<<", ">>", "..", "<-",
];

/// Токен: нормалізований текст і байтові межі `start..end` у підготовленому тексті.
struct Tok {
    text: String,
    start: usize,
    end: usize,
}

/// Готує файл до пошуку. Дерево, токени й позиції не виходять за межі виклику.
pub fn prepare(content: &[u8]) -> Result<Prepared, ScoreError> {
    rust_source::with_file(content, |parsed| {
        let body = parsed.body;
        let starts = line_starts(body);
        let ascii: Vec<bool> = (0..starts.len())
            .map(|i| {
                let end = starts.get(i + 1).copied().unwrap_or(body.len());
                body.as_bytes()[starts[i]..end].is_ascii()
            })
            .collect();
        let mut walker = Walker {
            body,
            starts: &starts,
            ascii,
            out: Vec::new(),
        };
        walker.walk(parsed.tokens.clone());

        let mut rows: Vec<Row> = Vec::new();
        let mut current: Option<usize> = None;
        for tok in walker.out {
            let first = line_of(&starts, tok.start);
            let last = line_of(&starts, tok.end - 1);
            if current == Some(first) {
                let row = rows.last_mut().expect("рядок існує");
                row.tokens.push(tok.text);
                row.end_line = row.end_line.max(last);
            } else {
                current = Some(first);
                rows.push(Row {
                    tokens: vec![tok.text],
                    start_line: first,
                    end_line: last,
                });
            }
        }
        Prepared {
            lines: starts.len() as u64,
            rows: collapse_runs(rows),
        }
    })
}

/// Фізичний рядок (з нуля), якому належить байт.
fn line_of(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|&s| s <= offset) - 1
}

struct Walker<'a> {
    body: &'a str,
    starts: &'a [usize],
    ascii: Vec<bool>,
    out: Vec<Tok>,
}

impl Walker<'_> {
    /// Байтове зміщення позиції; колонка `proc-macro2` — у символах.
    fn offset(&self, line: usize, column: usize) -> usize {
        let at = self.starts[line - 1];
        if self.ascii[line - 1] {
            return at + column;
        }
        let rest = &self.body[at..];
        at + rest
            .char_indices()
            .nth(column)
            .map_or(rest.len(), |(i, _)| i)
    }

    fn range(&self, span: Span) -> (usize, usize) {
        let (s, e) = (span.start(), span.end());
        (self.offset(s.line, s.column), self.offset(e.line, e.column))
    }

    fn push(&mut self, start: usize, end: usize, text: &str) {
        self.out.push(Tok {
            text: text.to_owned(),
            start,
            end,
        });
    }

    /// Закриває серію суміжних знаків: зліва направо за найдовшим відомим складеним знаком.
    fn flush(&mut self, run: &mut Vec<(usize, usize)>) {
        let body = self.body;
        let mut i = 0;
        while i < run.len() {
            let mut len = 1;
            for n in [3usize, 2] {
                if i + n <= run.len() {
                    let text = &body[run[i].0..run[i + n - 1].1];
                    if OPS3.contains(&text) || OPS2.contains(&text) {
                        len = n;
                        break;
                    }
                }
            }
            let (start, end) = (run[i].0, run[i + len - 1].1);
            self.push(start, end, &body[start..end]);
            i += len;
        }
        run.clear();
    }

    fn walk(&mut self, stream: TokenStream) {
        let mut run: Vec<(usize, usize)> = Vec::new();
        let mut iter = stream.into_iter().peekable();
        while let Some(tree) = iter.next() {
            match tree {
                TokenTree::Punct(p) => {
                    if p.as_char() == '#' && is_doc_comment(self.body, self.starts, p.span()) {
                        // Синтетичний `#[doc = "…"]` цілком походить із коментаря.
                        self.flush(&mut run);
                        if matches!(iter.peek(), Some(TokenTree::Punct(b)) if b.as_char() == '!') {
                            iter.next();
                        }
                        iter.next();
                        continue;
                    }
                    let (start, end) = self.range(p.span());
                    if p.as_char() == '\''
                        && let Some(TokenTree::Ident(id)) = iter.peek()
                    {
                        let (id_start, id_end) = self.range(id.span());
                        if id_start == end {
                            self.flush(&mut run);
                            let body = self.body;
                            self.push(start, id_end, &body[start..id_end]);
                            iter.next();
                            continue;
                        }
                    }
                    if run.last().is_some_and(|last| last.1 != start) {
                        self.flush(&mut run);
                    }
                    run.push((start, end));
                }
                TokenTree::Ident(id) => {
                    self.flush(&mut run);
                    let (start, end) = self.range(id.span());
                    let body = self.body;
                    self.push(start, end, &body[start..end]);
                }
                TokenTree::Literal(lit) => {
                    self.flush(&mut run);
                    let (start, end) = self.range(lit.span());
                    let text = &self.body[start..end];
                    let text = if text.starts_with(|c: char| c.is_ascii_digit()) {
                        text
                    } else {
                        LITERAL
                    };
                    let text = text.to_owned();
                    self.out.push(Tok { text, start, end });
                }
                TokenTree::Group(group) => {
                    self.flush(&mut run);
                    let delimited = group.delimiter() != Delimiter::None;
                    if delimited {
                        let (start, _) = self.range(group.span_open());
                        let body = self.body;
                        self.push(start, start + 1, &body[start..start + 1]);
                    }
                    self.walk(group.stream());
                    if delimited {
                        let (start, _) = self.range(group.span_close());
                        let body = self.body;
                        self.push(start, start + 1, &body[start..start + 1]);
                    }
                }
            }
        }
        self.flush(&mut run);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prep(src: &str) -> Prepared {
        rust_source::on_worker(|| prepare(src.as_bytes()).unwrap()).unwrap()
    }

    /// Токени фрагмента, написаного всередині `m!{ … }` (дозволений будь-який лексично коректний
    /// потік); обгортка з потоку знімається.
    fn flat(src: &str) -> Vec<String> {
        let all = tokens(&format!("m!{{{src}}}"));
        all[3..all.len() - 1].to_vec()
    }

    fn tokens(src: &str) -> Vec<String> {
        prep(src)
            .rows
            .into_iter()
            .flat_map(|r| r.tokens)
            .map(|t| if t == LITERAL { "LIT".into() } else { t })
            .collect()
    }

    #[test]
    fn operators_use_longest_written_match() {
        assert_eq!(flat("a::b -> c"), ["a", "::", "b", "->", "c"]);
        assert_eq!(flat("x ..= y"), ["x", "..=", "y"]);
        assert_eq!(flat("x<<=y>>=z"), ["x", "<<=", "y", ">>=", "z"]);
        assert_eq!(
            flat("a: Vec<Vec<u8>>"),
            ["a", ":", "Vec", "<", "Vec", "<", "u8", ">>"]
        );
        // Пробіл чи коментар розриває суміжність.
        assert_eq!(flat("a : : b"), ["a", ":", ":", "b"]);
        assert_eq!(flat("a =/**/> b"), ["a", "=", ">", "b"]);
        assert_eq!(flat("a ... b <- c"), ["a", "...", "b", "<-", "c"]);
    }

    #[test]
    fn lifetimes_literals_and_delimiters() {
        assert_eq!(flat("&'a x"), ["&", "'a", "x"]);
        assert_eq!(
            flat("f(\"s\", r#\"r\"#, b'x', 'c', 1u8, c\"z\")"),
            [
                "f", "(", "LIT", ",", "LIT", ",", "LIT", ",", "LIT", ",", "1u8", ",", "LIT", ")"
            ]
        );
        assert_eq!(flat("r#fn LITERAL"), ["r#fn", "LITERAL"]);
        assert_ne!(flat("LITERAL"), flat("\"x\""));
    }

    #[test]
    fn trivia_adds_no_tokens_but_explicit_doc_does() {
        assert_eq!(
            tokens("\u{feff}#!/usr/bin/env x\n// c\n/// d\n/** e */ m!{a}\n"),
            ["m", "!", "{", "a", "}"]
        );
        assert_eq!(
            flat("#[doc = \"x\"] a"),
            ["#", "[", "doc", "=", "LIT", "]", "a"]
        );
    }

    #[test]
    fn coordinates_follow_lf_and_unicode() {
        let p = prep("fn ü() {\r\n  let s = \"a\nb\"; }\n");
        assert_eq!(p.lines, 4);
        assert_eq!((p.rows[0].start_line, p.rows[0].end_line), (0, 0));
        assert_eq!((p.rows[1].start_line, p.rows[1].end_line), (1, 2));
        // Одинокий CR рядка не завершує.
        assert_eq!(prep("m!{a\rb}").lines, 1);
        let p = prep("/* Зауваження */ fn f() {}\nfn ü() {}\n");
        assert_eq!(p.rows.len(), 2);
    }
}
