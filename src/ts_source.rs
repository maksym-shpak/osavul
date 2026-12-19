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

/// Режим Oxc за режимом реєстру; `None` для будь-якого ключа поза TypeScript.
fn source_type_of(path: &[u8]) -> Option<SourceType> {
    match parser_of(path)? {
        Parser::Tsx => Some(SourceType::tsx()),
        Parser::Dts => Some(SourceType::d_ts()),
        Parser::Ts => Some(SourceType::ts()),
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
    fn unsupported_key_is_not_parsed_as_typescript() {
        for k in ["a.js", "a.mts", "a.TS", "a.rs", "a.py", "a"] {
            assert_eq!(both(k, "const x = 1;"), [false, false], "{k}");
            assert_eq!(
                with_program(k.as_bytes(), b"const x = 1;", |_| 0),
                Err(ScoreError::Unsupported)
            );
        }
    }
}
