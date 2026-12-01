//! Методика `rust-loc` 1: кількість різних фізичних рядків, яких торкається хоча б один написаний
//! токен коду. Прийняття файла визначає `syn::parse_file` (режим А, без `rustc`); рядки беруться
//! з позицій токенів окремого лексування вихідного тексту, до розгортання макросів і `cfg`.

use std::collections::BTreeSet;

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};

use crate::ts_source::ScoreError;

/// Бал файла за сирим вмістом. Часткового балу немає: відмова на будь-якому етапі скасовує його.
pub fn score(content: &[u8]) -> Result<u64, ScoreError> {
    // Карта джерел `proc-macro2` живе до кінця потоку й росте з кожним файлом; guard звільняє її
    // після того, як усі AST, токени й позиції файла вже вибули (також при ранній відмові).
    let _release = SpanRelease;
    score_file(content)
}

struct SpanRelease;

impl Drop for SpanRelease {
    fn drop(&mut self) {
        proc_macro2::extra::invalidate_current_thread_spans();
    }
}

fn score_file(content: &[u8]) -> Result<u64, ScoreError> {
    let text = std::str::from_utf8(content).map_err(|_| ScoreError::InvalidUtf8)?;
    let file = syn::parse_file(text).map_err(|_| ScoreError::Syntax)?;

    // Заголовок відокремлює сам `syn`: shebang не містить кінцевого LF, тож рядки зрізу збігаються
    // з рядками файла.
    let mut offset = if text.starts_with('\u{feff}') { 3 } else { 0 };
    if let Some(shebang) = &file.shebang {
        offset += shebang.len();
    }
    let body = &text[offset..];
    let tokens: TokenStream = body.parse().map_err(|_| ScoreError::Syntax)?;

    let mut counter = Counter {
        body,
        starts: line_starts(body),
        lines: BTreeSet::new(),
    };
    counter.walk(tokens);
    Ok(counter.lines.len() as u64)
}

/// Початки рядків за LF: лише їх рахує `proc-macro2`; одинокий CR рядка не завершує.
fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    starts
}

struct Counter<'a> {
    body: &'a str,
    starts: Vec<usize>,
    lines: BTreeSet<usize>,
}

impl Counter<'_> {
    fn mark(&mut self, span: Span) {
        for line in span.start().line..=span.end().line {
            self.lines.insert(line);
        }
    }

    /// Чи починається вихідний текст у цій позиції документаційним коментарем, а не `#`.
    fn is_doc_comment(&self, span: Span) -> bool {
        let start = span.start();
        let Some(&line_start) = self.starts.get(start.line.wrapping_sub(1)) else {
            return false;
        };
        let rest = &self.body[line_start..];
        let at = rest
            .char_indices()
            .nth(start.column)
            .map_or(rest.len(), |(i, _)| i);
        let rest = &rest[at..];
        rest.starts_with("//") || rest.starts_with("/*")
    }

    fn walk(&mut self, stream: TokenStream) {
        let mut iter = stream.into_iter().peekable();
        while let Some(tree) = iter.next() {
            match tree {
                TokenTree::Punct(p) if p.as_char() == '#' && self.is_doc_comment(p.span()) => {
                    // Синтетичний `#[doc = "…"]` (або `#![…]`) цілком походить із коментаря.
                    if matches!(iter.peek(), Some(TokenTree::Punct(b)) if b.as_char() == '!') {
                        iter.next();
                    }
                    iter.next();
                }
                TokenTree::Punct(p) => self.mark(p.span()),
                TokenTree::Ident(i) => self.mark(i.span()),
                TokenTree::Literal(l) => self.mark(l.span()),
                TokenTree::Group(g) => {
                    if g.delimiter() != Delimiter::None {
                        self.mark(g.span_open());
                        self.mark(g.span_close());
                    }
                    self.walk(g.stream());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(src: &str) -> Result<u64, ScoreError> {
        score(src.as_bytes())
    }

    #[test]
    fn comments_and_blank_lines_score_zero() {
        assert_eq!(loc(""), Ok(0));
        assert_eq!(loc("\n\n  \n"), Ok(0));
        assert_eq!(
            loc("// a\n/* b /* nested\n */ c */\n//! e\n/*! f */\n"),
            Ok(0)
        );
        assert_eq!(loc("/*! e */\n/** d */\nfn f() {}\n"), Ok(1));
        assert_eq!(loc("//! inner\n/// outer\nfn f() {}\n"), Ok(1));
    }

    #[test]
    fn code_next_to_comment_counts_once() {
        assert_eq!(loc("fn f() {} // c\n/* x */ fn g() {} /* y */"), Ok(2));
    }

    #[test]
    fn explicit_doc_attribute_is_code() {
        let doc = loc("/// text\nfn f() {}\n").unwrap();
        let attr = loc("#[doc = \" text\"]\nfn f() {}\n").unwrap();
        assert_eq!(attr, doc + 1);
    }

    #[test]
    fn bom_and_shebang_are_not_code() {
        assert_eq!(loc("\u{feff}fn f() {}"), Ok(1));
        assert_eq!(loc("#!/usr/bin/env x\nfn f() {}\n"), Ok(1));
        assert_eq!(loc("\u{feff}#!/usr/bin/env x\r\nfn f() {}\r\n"), Ok(1));
        assert_eq!(loc("#!/usr/bin/env x"), Ok(0));
    }

    #[test]
    fn inner_attribute_is_not_shebang() {
        for src in [
            "#![allow(dead_code)]\n",
            "#! [allow(dead_code)]\n",
            "#!/* c */[allow(dead_code)]\n",
            "#!\n[allow(dead_code)]\n",
        ] {
            let expected = if src.contains("\n[") { 2 } else { 1 };
            assert_eq!(loc(src), Ok(expected), "{src:?}");
        }
    }

    #[test]
    fn last_line_without_lf_and_crlf() {
        assert_eq!(loc("fn f() {\n}"), Ok(2));
        assert_eq!(loc("fn f() {\r\n\r\n}\r\n"), Ok(2));
        assert_eq!(loc("// c\r\nfn f() {}\r\n"), Ok(1));
    }

    #[test]
    fn group_delimiters_on_own_lines_count() {
        assert_eq!(loc("fn f(\n)\n{\n}\n"), Ok(4));
        assert_eq!(loc("m! {\n}\n"), Ok(2));
    }

    #[test]
    fn literals_keep_markers_and_inner_blank_lines() {
        assert_eq!(loc("const A: &str = \"// x /* y\";\n"), Ok(1));
        assert_eq!(loc("const A: &str = \"a\n\nb\";\n"), Ok(3));
        assert_eq!(loc("const A: &str = r#\"a\n\n// b\"#;\n"), Ok(3));
        assert_eq!(loc("const A: &str = \"a\nb\";\n"), Ok(2));
    }

    #[test]
    fn unicode_before_token() {
        assert_eq!(loc("/* Зауваження */ fn f() {}\nfn ü() {}\n"), Ok(2));
        assert_eq!(loc("// Це\n/* αβ */ #[doc = \"x\"] fn g() {}\n"), Ok(1));
    }

    #[test]
    fn macros_and_cfg_are_not_expanded() {
        assert_eq!(
            loc("macro_rules! m {\n    () => { 1 };\n}\nm!(\n  a\n);\n#[cfg(test)]\nmod t {}\n"),
            Ok(8)
        );
    }

    #[test]
    fn failures_have_no_partial_score() {
        assert_eq!(score(b"fn f() {}\n\xff"), Err(ScoreError::InvalidUtf8));
        assert_eq!(loc("fn f() {}\nfn g( {\n"), Err(ScoreError::Syntax));
        assert_eq!(
            loc("fn f() {}\nfn g() { let x = (1 +); }\n"),
            Err(ScoreError::Syntax)
        );
    }

    #[test]
    fn accepted_and_rejected_measured_inputs() {
        assert_eq!(loc("fn gen() {}\n"), Ok(1));
        assert_eq!(loc("fn f() { become g(); }\n"), Ok(1));
        for src in [
            "fn f() { let _ = gen { yield 1; }; }",
            "fn f() { do yeet 1; }",
            "final fn f() {}",
            "fn async() {}",
            "fn try() {}",
            "trait T { fn f(u8); }",
        ] {
            assert_eq!(loc(src), Err(ScoreError::Syntax), "{src}");
        }
    }

    #[test]
    fn sequential_files_do_not_shift_positions() {
        for _ in 0..3 {
            assert_eq!(loc("\n\nfn a() {\n}\n"), Ok(2));
            assert_eq!(loc("// x\nfn b() {}\n"), Ok(1));
        }
    }
}
