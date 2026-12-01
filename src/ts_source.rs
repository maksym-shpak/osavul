//! Спільний розбір TypeScript для всіх методик (дерево або токени): декодування, BOM,
//! режим `.d.ts`, діагностики. Підрахунку модуль не виконує: його робить `walk` викликача.

use oxc_allocator::Allocator;
use oxc_ast::ast::Program;
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{ParseOptions, Parser, Token};
use oxc_span::SourceType;

/// Причина, з якої файл не отримує балу; часткового балу не буває.
#[derive(Debug, PartialEq, Eq)]
pub enum ScoreError {
    /// Вміст не є коректним UTF-8.
    InvalidUtf8,
    /// Парсер повернув хоча б одну діагностику, навіть якщо відновив дерево.
    Syntax,
}

impl ScoreError {
    /// Стабільна причина для звіту.
    pub fn reason(&self) -> &'static str {
        match self {
            ScoreError::InvalidUtf8 => "invalid-utf8",
            ScoreError::Syntax => "syntax-error",
        }
    }
}

/// Підтримувані суфікси TypeScript у порядку публікації; порівняння байтове, з урахуванням регістру.
pub const SUFFIXES: [&str; 2] = [".ts", ".tsx"];

/// Чи належить ключ до TypeScript за точним байтовим завершенням (`.d.ts` — це `.ts`).
pub fn is_typescript(key: &[u8]) -> bool {
    SUFFIXES.iter().any(|s| key.ends_with(s.as_bytes()))
}

/// Режим Oxc за шляхом: `.tsx` — TSX, `.d.ts` — оголошення, решта — звичайний TypeScript.
fn source_type_of(path: &[u8]) -> SourceType {
    if path.ends_with(b".tsx") {
        SourceType::tsx()
    } else if path.ends_with(b".d.ts") {
        SourceType::d_ts()
    } else {
        SourceType::ts()
    }
}

/// Декодує вміст як UTF-8, відкидає BOM і за суфіксом шляху обирає режим розбору.
fn prepare<'a>(path: &[u8], content: &'a [u8]) -> Result<(&'a str, SourceType), ScoreError> {
    let text = std::str::from_utf8(content).map_err(|_| ScoreError::InvalidUtf8)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    Ok((text, source_type_of(path)))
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
    let ret = Parser::new(&allocator, text, source_type)
        .with_options(options())
        .parse();
    // Відновлене дерево з діагностикою теж є помилкою.
    if !ret.diagnostics.is_empty() {
        return Err(ScoreError::Syntax);
    }
    Ok(walk(&ret.program))
}

/// Те саме, але замість дерева віддає текст без BOM і токени коду в порядку джерела;
/// їхні байтові межі відраховано саме від цього тексту.
pub fn with_tokens<F>(path: &[u8], content: &[u8], walk: F) -> Result<u64, ScoreError>
where
    F: FnOnce(&str, &[Token]) -> u64,
{
    with_parsed(path, content, |text, _, tokens| walk(text, tokens))
}

/// Дерево, текст без BOM і токени одного розбору; результат `walk` (з власною пам'яттю)
/// переживає алокатор. Діагностика будь-якого виду відхиляє файл.
pub fn with_parsed<T, F>(path: &[u8], content: &[u8], walk: F) -> Result<T, ScoreError>
where
    F: FnOnce(&str, &Program<'_>, &[Token]) -> T,
{
    let (text, source_type) = prepare(path, content)?;
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, text, source_type)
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
    fn suffixes_are_exact_and_case_sensitive() {
        for k in ["a.ts", "a.tsx", "a.d.ts", "x/a.tsx"] {
            assert!(is_typescript(k.as_bytes()), "{k}");
        }
        for k in ["a.TSX", "a.TS", "a.jsx", "a.mts", "a.cts", "a.tsx.bak", "a.js"] {
            assert!(!is_typescript(k.as_bytes()), "{k}");
        }
        assert_eq!(SUFFIXES, [".ts", ".tsx"]);
    }

    #[test]
    fn mode_follows_path_in_both_entry_points() {
        assert_eq!(both("a.tsx", "const x = <A b=\"1\">t</A>;"), [true, true]);
        assert_eq!(both("a.ts", "const x = <A b=\"1\">t</A>;"), [false, false]);
        assert_eq!(both("a.d.ts", "declare const x: number;"), [true, true]);
        assert_eq!(both("a.ts", "const y = <number>x;"), [true, true]);
        assert_eq!(both("a.tsx", "const y = <number>x;"), [false, false]);
    }
}
