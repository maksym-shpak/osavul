//! Спільний розбір TypeScript для всіх методик (дерево або токени): декодування, BOM,
//! режим `.d.ts`, діагностики. Підрахунку модуль не виконує: його робить `walk` викликача.

use oxc_allocator::Allocator;
use oxc_ast::ast::Program;
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{ParseOptions, Parser as OxcParser, Token};

use crate::source_kind::{Parser, parser_of};
use oxc_span::SourceType;

/// Причина, з якої файл не отримує балу; часткового балу не буває.
#[derive(Debug, PartialEq, Eq)]
pub enum ScoreError {
    /// Вміст не є коректним UTF-8.
    InvalidUtf8,
    /// Парсер повернув хоча б одну діагностику, навіть якщо відновив дерево.
    Syntax,
    /// Ключ не має режиму TypeScript: розбирати його як TypeScript не можна.
    Unsupported,
    /// Rust-файл перевищує межу допуску `rust_source` ще до розбору.
    NestingLimit,
}

impl ScoreError {
    /// Стабільна причина для звіту.
    pub fn reason(&self) -> &'static str {
        match self {
            ScoreError::InvalidUtf8 => "invalid-utf8",
            ScoreError::Syntax => "syntax-error",
            ScoreError::Unsupported => "unsupported",
            ScoreError::NestingLimit => "nesting-limit",
        }
    }
}

fn source_type_of(path: &[u8]) -> Option<SourceType> {
    match parser_of(path)? {
        Parser::Tsx => Some(SourceType::tsx()),
        Parser::Dts => Some(SourceType::d_ts()),
        Parser::Ts => Some(SourceType::ts()),
        // `unambiguous` обирає script чи модуль за синтаксисом; JSX дозволений у `.js`/`.jsx`.
        Parser::Js => Some(SourceType::jsx().with_unambiguous(true)),
        Parser::Mjs => Some(SourceType::mjs()),
        Parser::Cjs => Some(SourceType::cjs()),
        Parser::Mts => Some(SourceType::ts().with_module(true)),
        Parser::Cts => Some(SourceType::ts().with_commonjs(true)),
        Parser::DMts => Some(SourceType::d_ts().with_module(true)),
        Parser::DCts => Some(SourceType::d_ts().with_commonjs(true)),
        Parser::Rust => None,
    }
}

fn prepare<'a>(path: &[u8], content: &'a [u8]) -> Result<(&'a str, SourceType), ScoreError> {
    let source_type = source_type_of(path).ok_or(ScoreError::Unsupported)?;
    let text = std::str::from_utf8(content).map_err(|_| ScoreError::InvalidUtf8)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    Ok((text, source_type))
}

fn options() -> ParseOptions {
    ParseOptions {
        parse_regular_expression: true,
        ..ParseOptions::default()
    }
}

/// Розбирає файл (шлях лише обирає режим `.d.ts`) і виконує `walk` над деревом,
/// поки живе алокатор.
pub fn with_program<F>(path: &[u8], content: &[u8], walk: F) -> Result<u64, ScoreError>
where
    F: FnOnce(&Program<'_>) -> u64,
{
    let (text, source_type) = prepare(path, content)?;
    let allocator = Allocator::default();
    let ret = OxcParser::new(&allocator, text, source_type)
        .with_options(options())
        .parse();
    // Відновлене дерево з діагностикою теж є помилкою.
    if !ret.diagnostics.is_empty() {
        return Err(ScoreError::Syntax);
    }
    Ok(walk(&ret.program))
}

/// Дерево, текст без BOM і токени одного розбору; результат `walk` (з власною пам'яттю)
/// переживає алокатор. Діагностика будь-якого виду відхиляє файл.
pub fn with_parsed<T, F>(path: &[u8], content: &[u8], walk: F) -> Result<T, ScoreError>
where
    F: FnOnce(&str, &Program<'_>, &[Token]) -> T,
{
    let (text, source_type) = prepare(path, content)?;
    let allocator = Allocator::default();
    let ret = OxcParser::new(&allocator, text, source_type)
        .with_options(options())
        .with_config(TokensParserConfig)
        .parse();
    if !ret.diagnostics.is_empty() {
        return Err(ScoreError::Syntax);
    }
    Ok(walk(text, &ret.program, ret.tokens.as_slice()))
}

/// Байтові зсуви початків фізичних рядків за ECMAScript: LF, CR, CRLF (один кінець),
/// U+2028, U+2029.
pub fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let bytes = text.as_bytes();
    for (i, c) in text.char_indices() {
        match c {
            '\n' | '\u{2028}' | '\u{2029}' => starts.push(i + c.len_utf8()),
            '\r' if bytes.get(i + 1) != Some(&b'\n') => starts.push(i + 1),
            _ => {}
        }
    }
    starts
}

/// Індекс (з нуля) фізичного рядка, що містить байт `offset`.
pub fn line_of(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|&s| s <= offset) - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn both(path: &str, src: &str) -> [bool; 2] {
        let p = path.as_bytes();
        [
            with_program(p, src.as_bytes(), |_| 0).is_ok(),
            with_parsed(p, src.as_bytes(), |_, _, _| 0).is_ok(),
        ]
    }

    #[test]
    fn mode_follows_path_in_both_entry_points() {
        assert_eq!(both("a.tsx", "const x = <A b=\"1\">t</A>;"), [true, true]);
        assert_eq!(both("a.ts", "const x = <A b=\"1\">t</A>;"), [false, false]);
        assert_eq!(both("a.d.ts", "declare const x: number;"), [true, true]);
        assert_eq!(both("a.ts", "const y = <number>x;"), [true, true]);
        assert_eq!(both("a.tsx", "const y = <number>x;"), [false, false]);
    }

    #[test]
    fn unsupported_key_is_not_parsed() {
        for k in ["a.TS", "a.rs", "a.py", "a.mtsx", "a"] {
            assert_eq!(both(k, "const x = 1;"), [false, false], "{k}");
            assert_eq!(
                with_program(k.as_bytes(), b"const x = 1;", |_| 0),
                Err(ScoreError::Unsupported)
            );
        }
    }

    #[test]
    fn javascript_modes_accept_their_forms() {
        let esm = "import a from 'a';\nexport const b = a;\nexport default function f() {}\n";
        let cjs = "const a = require('a');\nmodule.exports = { a };\n";
        let jsx = "const x = <A b=\"1\">t</A>;\n";
        for (path, src) in [
            ("a.js", esm),
            ("a.js", cjs),
            ("a.js", jsx),
            ("a.jsx", jsx),
            ("a.mjs", esm),
            ("a.cjs", cjs),
            ("a.mts", esm),
            ("a.cts", cjs),
            ("a.cts", "import fs = require('fs');\nexport = fs;\n"),
            ("a.d.mts", "export declare const x: number;\n"),
            ("a.d.cts", "declare const x: number;\nexport = x;\n"),
        ] {
            assert_eq!(both(path, src), [true, true], "{path}: {src}");
        }
    }

    #[test]
    fn javascript_rejects_typescript_and_mode_specific_syntax() {
        for (path, src) in [
            ("a.js", "const x: number = 1;"),
            ("a.js", "const y = <number>x;"),
            ("a.js", "interface A {}"),
            ("a.js", "declare const x: number;"),
            ("a.js", "import type { A } from 'a';"),
            ("a.js", "export type A = number;"),
            ("a.js", "import fs = require('fs');"),
            ("a.mjs", "const x = <A/>;"),
            ("a.cjs", "const x = <A/>;"),
            ("a.cjs", "import a from 'a';"),
            ("a.mts", "const x = <A/>;"),
        ] {
            assert_eq!(both(path, src), [false, false], "{path}: {src}");
        }
    }

    #[test]
    fn top_level_forms_differ_by_mode() {
        assert_eq!(both("a.cjs", "return 1;"), [true, true]);
        // `unambiguous` у `.js` не вмикає CommonJS-обгортку: return верхнього рівня відхиляється.
        assert_eq!(both("a.js", "return 1;"), [false, false]);
        assert_eq!(both("a.mjs", "return 1;"), [false, false]);
        assert_eq!(
            both("a.mts", "await 1;\nconst u = import.meta.url;"),
            [true, true]
        );
        assert_eq!(both("a.cts", "await 1;"), [false, false]);
        assert_eq!(both("a.cts", "const u = import.meta.url;"), [false, false]);
        assert_eq!(both("a.mjs", "await 1;"), [true, true]);
    }

    #[test]
    fn bom_utf8_and_recovered_trees_follow_the_same_rules() {
        for path in [
            "a.js", "a.mjs", "a.cjs", "a.mts", "a.cts", "a.d.mts", "a.d.cts",
        ] {
            let mut bom = b"\xef\xbb\xbf".to_vec();
            bom.extend_from_slice(if path.contains(".d.") {
                b"declare const x: number;"
            } else {
                b"var x = 1;"
            });
            assert!(with_program(path.as_bytes(), &bom, |_| 0).is_ok(), "{path}");
            assert!(
                with_parsed(path.as_bytes(), &bom, |_, _, _| 0).is_ok(),
                "{path}"
            );
            assert_eq!(
                with_program(path.as_bytes(), b"var x = \xff;", |_| 0),
                Err(ScoreError::InvalidUtf8)
            );
            assert_eq!(
                with_parsed(path.as_bytes(), b"var x = \xff;", |_, _, _| 0).err(),
                Some(ScoreError::InvalidUtf8)
            );
        }
        assert_eq!(both("a.js", "let a = 1; let a = 2;"), [true, true]);
        assert_eq!(both("a.js", "var = ;"), [false, false]);
    }

    /// Допуск обох входів для кожного файла корпусу `js-family` збігається з колонкою `parse`.
    #[test]
    fn js_family_corpus_parse_outcome_matches_expected_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/js-family");
        let table = std::fs::read_to_string(dir.join("expected.tsv")).unwrap();
        let mut rows = 0;
        for line in table.lines().skip(1) {
            let mut cols = line.split('\t');
            let (path, parse) = (cols.next().unwrap(), cols.next().unwrap());
            let bytes = std::fs::read(dir.join(path)).unwrap();
            let want = if parse == "ok" { None } else { Some(parse) };
            let tree = with_program(path.as_bytes(), &bytes, |_| 0);
            let tokens = with_parsed(path.as_bytes(), &bytes, |_, _, _| 0);
            assert_eq!(tree.as_ref().err().map(|e| e.reason()), want, "{path}");
            assert_eq!(tokens.as_ref().err().map(|e| e.reason()), want, "{path}");
            rows += 1;
        }
        assert_eq!(rows, 10);
    }
}
