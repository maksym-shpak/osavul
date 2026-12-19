//! Класифікація згенерованого й мініфікованого коду для шести нових суфіксів JavaScript/TS
//! (`.js`, `.jsx`, `.mjs`, `.cjs`, `.mts`, `.cts`; декларації `.d.mts`/`.d.cts` належать до
//! `.mts`/`.cts`). Старі суфікси цим правилом не зачіпаються. Ознаки: компонент імені
//! `.min`/`.generated` (без читання вмісту), вступний коментар із маркером і підтверджена щільність.
//! Одиниці щільності: байти вмісту, символи Unicode без роздільників рядків ECMAScript.

use oxc_ast::ast::{JSXText, TemplateElement};
use oxc_ast_visit::Visit;

use crate::ts_source::with_parsed;

/// Мінімальний розмір вмісту в байтах для кандидата за щільністю.
pub const MIN_BYTES: usize = 4096;
/// Фізичний рядок вважається довгим від цієї кількості символів включно.
pub const LONG_LINE_CHARS: usize = 1000;
/// Частка символів у довгих рядках (відсотки, включно), без округлення.
pub const DENSITY_PERCENT: usize = 90;

const NEW_SUFFIXES: [&[u8]; 6] = [b".js", b".jsx", b".mjs", b".cjs", b".mts", b".cts"];

/// Підстава виключення.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Компонент `.min` або `.generated` перед розширенням.
    Name,
    /// Вступний коментар із маркером генерації.
    Marker,
    /// Підтверджена щільність мініфікованого бандла.
    Density,
}

impl Reason {
    /// Текст причини для діагностики.
    pub fn describe(self) -> &'static str {
        match self {
            Reason::Name => "компонент імені .min або .generated",
            Reason::Marker => "вступний маркер згенерованого коду",
            Reason::Density => "щільність мініфікованого коду",
        }
    }
}

/// Чи підпадає ключ під правило (лише шість нових кінцевих суфіксів).
pub fn applies(key: &[u8]) -> bool {
    NEW_SUFFIXES.iter().any(|s| key.ends_with(s))
}

/// Ознака за самим іменем; вміст не потрібен.
pub fn by_name(key: &[u8]) -> bool {
    if !applies(key) {
        return false;
    }
    let stem = [&b".d.mts"[..], b".d.cts"]
        .iter()
        .chain(NEW_SUFFIXES.iter())
        .find_map(|s| key.strip_suffix(*s))
        .unwrap_or(key);
    stem.ends_with(b".min") || stem.ends_with(b".generated")
}

/// Повна класифікація за ключем і вмістом; `None` — файл лишається для аналізу.
pub fn classify(key: &[u8], content: &[u8]) -> Option<Reason> {
    if !applies(key) {
        return None;
    }
    if by_name(key) {
        return Some(Reason::Name);
    }
    let lossy = String::from_utf8_lossy(content);
    let text = lossy.strip_prefix('\u{feff}').unwrap_or(&lossy);
    if has_leading_marker(text) {
        return Some(Reason::Marker);
    }
    if content.len() >= MIN_BYTES
        && std::str::from_utf8(content).is_ok()
        && is_dense(&line_lengths(text, &[]))
        && confirmed_by_code(key, content)
    {
        return Some(Reason::Density);
    }
    None
}

fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Маркер в одному з окремих коментарів до першого токена коду.
fn has_leading_marker(text: &str) -> bool {
    let mut rest = text;
    if rest.starts_with("#!") {
        rest = rest.find(is_line_terminator).map_or("", |i| &rest[i..]);
    }
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let comment = if let Some(r) = rest.strip_prefix("//") {
            let end = r.find(is_line_terminator).unwrap_or(r.len());
            rest = &r[end..];
            &r[..end]
        } else if let Some(r) = rest.strip_prefix("/*") {
            let end = r.find("*/").unwrap_or(r.len());
            rest = r.get(end + 2..).unwrap_or("");
            &r[..end]
        } else {
            return false;
        };
        if comment.contains("@generated")
            || (comment.contains("Code generated") && comment.contains("DO NOT EDIT"))
        {
            return true;
        }
    }
}

/// Кількість символів коду в кожному фізичному рядку; байтові діапазони `excluded` не рахуються.
/// Кінець рядка — LF, CR, CRLF (один), U+2028, U+2029 — у довжину не входить.
fn line_lengths(text: &str, excluded: &[(usize, usize)]) -> Vec<usize> {
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for &(s, e) in excluded {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    let (mut lens, mut cur, mut r) = (Vec::new(), 0usize, 0usize);
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if is_line_terminator(c) {
            if c == '\r' && chars.peek().is_some_and(|&(_, n)| n == '\n') {
                chars.next();
            }
            lens.push(std::mem::take(&mut cur));
            continue;
        }
        while r < merged.len() && merged[r].1 <= i {
            r += 1;
        }
        if !(r < merged.len() && merged[r].0 <= i) {
            cur += 1;
        }
    }
    lens.push(cur);
    lens
}

/// Частка символів у довгих рядках не менша за поріг; порожній текст не відповідає.
fn is_dense(lens: &[usize]) -> bool {
    let total: usize = lens.iter().sum();
    let long: usize = lens.iter().filter(|&&n| n >= LONG_LINE_CHARS).sum();
    total > 0 && long * 100 >= total * DENSITY_PERCENT
}

#[derive(Default)]
struct Texts(Vec<(usize, usize)>);

impl<'a> Visit<'a> for Texts {
    fn visit_jsx_text(&mut self, it: &JSXText<'a>) {
        self.0.push((it.span.start as usize, it.span.end as usize));
    }

    fn visit_template_element(&mut self, it: &TemplateElement<'a>) {
        self.0.push((it.span.start as usize, it.span.end as usize));
    }
}

/// Повторна перевірка без коментарів, рядкових і шаблонних літералів та тексту JSX. Діагностика
/// розбору підтвердження не дає, але сама виключення не спричиняє.
fn confirmed_by_code(key: &[u8], content: &[u8]) -> bool {
    with_parsed(key, content, |text, program, tokens| {
        let mut texts = Texts::default();
        texts.visit_program(program);
        let mut ranges = texts.0;
        ranges.extend(
            program
                .comments
                .iter()
                .map(|c| (c.span.start as usize, c.span.end as usize)),
        );
        for t in tokens {
            let (s, e) = (t.start() as usize, t.end() as usize);
            if text[s..e].starts_with(['"', '\'']) {
                ranges.push((s, e));
            }
        }
        ranges.sort_unstable();
        is_dense(&line_lengths(text, &ranges))
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(key: &str, src: &str) -> Option<Reason> {
        classify(key.as_bytes(), src.as_bytes())
    }

    #[test]
    fn rule_applies_only_to_the_six_new_suffixes() {
        for k in [
            "a.js", "a.jsx", "a.mjs", "a.cjs", "a.mts", "a.cts", "a.d.mts", "a.d.cts",
        ] {
            assert!(applies(k.as_bytes()), "{k}");
        }
        for k in [
            "a.ts", "a.tsx", "a.d.ts", "a.rs", "a.min.ts", "a.JS", "a.min.rs",
        ] {
            assert!(!applies(k.as_bytes()), "{k}");
            assert_eq!(class(k, "// @generated\n"), None, "{k}");
        }
        assert_eq!(class("a.min.ts", "x"), None);
        assert_eq!(class("a.generated.tsx", "x"), None);
    }

    #[test]
    fn name_components_must_directly_precede_the_extension() {
        for k in [
            "a.min.js",
            "d/a.min.mjs",
            "a.generated.cts",
            "a.min.d.mts",
            "a.generated.jsx",
        ] {
            assert!(by_name(k.as_bytes()), "{k}");
        }
        for k in [
            "a.min.umd.js",
            "min.js",
            "a.minx.js",
            "a.min/b.js",
            "a.generated.d.ts",
            "a.js",
        ] {
            assert!(!by_name(k.as_bytes()), "{k}");
        }
        // Ім'я достатнє без читання вмісту, навіть для зіпсованого.
        assert_eq!(class("a.min.js", "var = ;"), Some(Reason::Name));
        assert_eq!(classify(b"a.min.js", b"\xff\xfe"), Some(Reason::Name));
    }

    #[test]
    fn leading_comment_markers_after_bom_and_shebang() {
        let cases = [
            ("// @generated\nvar a;", true),
            (
                "\u{feff}#!/usr/bin/env node\n/* @generated */\nvar a;",
                true,
            ),
            ("\u{feff}// Code generated by x. DO NOT EDIT.\nvar a;", true),
            (
                "  \n/* x */\n// y\n/* Code generated\n DO NOT EDIT */\nvar a;",
                true,
            ),
            ("// Code generated by x\n// DO NOT EDIT\nvar a;", false),
            ("// Code generated only\nvar a;", false),
            ("// DO NOT EDIT only\nvar a;", false),
            ("// code generated. do not edit\nvar a;", false),
            ("// @Generated\nvar a;", false),
            ("var a; // @generated\n", false),
            ("var s = '@generated';\n", false),
            ("var a;\n// @generated\n", false),
            ("#!/bin/node\nvar a;\n// @generated", false),
        ];
        for (src, want) in cases {
            let got = class("a.js", src) == Some(Reason::Marker);
            assert_eq!(got, want, "{src:?}");
        }
        // Явні ознаки працюють і для синтаксично зіпсованого файла, і для старих суфіксів — ні.
        assert_eq!(
            class("a.cjs", "// @generated\nvar = ;"),
            Some(Reason::Marker)
        );
        assert_eq!(class("a.ts", "// @generated\nvar a;"), None);
    }

    #[test]
    fn line_lengths_follow_ecmascript_terminators_and_exclusions() {
        assert_eq!(
            line_lengths("ab\r\ncd\ref\u{2028}g\u{2029}", &[]),
            [2, 2, 2, 1, 0]
        );
        assert_eq!(line_lengths("", &[]), [0]);
        // Кожен символ Unicode — одна одиниця, незалежно від байтів.
        assert_eq!(line_lengths("😀é", &[]), [2]);
        assert_eq!(line_lengths("abcdef\nxy", &[(1, 3), (2, 4)]), [3, 2]);
        assert!(!is_dense(&[0]));
    }

    #[test]
    fn density_boundaries_are_inclusive_and_exact() {
        // Поріг рядка: 999 символів не довгий, 1000 довгий (включно).
        assert!(!is_dense(&[LONG_LINE_CHARS - 1]));
        assert!(is_dense(&[LONG_LINE_CHARS]));
        // Рівно 90 % проходить, трохи нижче — ні; без округлення.
        assert!(is_dense(&[8991, 999]));
        assert!(!is_dense(&[8990, 999]));
        assert!(is_dense(&[1000, 111]));
        assert!(!is_dense(&[1000, 112]));
        // Рядок із 1000 символів Unicode, а не байтів.
        let wide = "😀".repeat(LONG_LINE_CHARS - 1);
        assert!(!is_dense(&line_lengths(&wide, &[])));
        assert!(is_dense(&line_lengths(&format!("{wide}😀"), &[])));
    }

    #[test]
    fn size_boundary_is_4096_bytes() {
        let make = |bytes: usize| {
            let body = "a;".repeat((bytes - 1) / 2);
            let mut s = format!("{body}\n");
            while s.len() < bytes {
                s.insert(0, ' ');
            }
            s
        };
        let at = make(MIN_BYTES);
        assert_eq!(at.len(), MIN_BYTES);
        assert_eq!(class("a.js", &at), Some(Reason::Density));
        let below = make(MIN_BYTES - 1);
        assert_eq!(below.len(), MIN_BYTES - 1);
        assert_eq!(class("a.js", &below), None);
    }

    #[test]
    fn long_authored_data_is_not_excluded() {
        let long = "x".repeat(4500);
        let cases = [
            format!("export const D = \"{long}\";\nexport const n = 1;\n"),
            format!("export const D = `{long}`;\nexport const n = 1;\n"),
            format!("export const D = `{long}${{n}}{long}`;\nlet n = 1;\n"),
            format!("// {long}\nexport const n = 1;\n"),
            format!("/* {long} */\nexport const n = 1;\n"),
            format!("export const V = <p>{long}</p>;\n"),
            format!(
                "export const n = 1;\n//# sourceMappingURL=data:application/json;base64,{long}\n"
            ),
            format!("export const D = '{long}';"),
        ];
        for src in &cases {
            assert_eq!(class("a.js", src), None, "{}", &src[..40]);
        }
        // Ті самі довгі дані без літералів і коментарів — код.
        let code = "a;".repeat(2500);
        assert_eq!(class("a.js", &code), Some(Reason::Density));
    }

    #[test]
    fn unconfirmed_density_due_to_diagnostics_keeps_the_file() {
        let src = format!("{}\nvar = ;\n", "a;".repeat(2500));
        assert_eq!(class("a.js", &src), None);
        assert_eq!(classify(b"a.js", &[b'a'; 5000]), Some(Reason::Density));
        let mut bad = vec![b'a'; 5000];
        bad[10] = 0xff;
        assert_eq!(classify(b"a.js", &bad), None);
        assert_eq!(class("a.js", ""), None);
    }

    #[test]
    fn corpus_classes_match_expected_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/js-family");
        let table = std::fs::read_to_string(dir.join("expected.tsv")).unwrap();
        let mut seen = 0;
        for line in table.lines().skip(1) {
            let cols: Vec<&str> = line.split('\t').collect();
            let (path, class) = (cols[0], cols[7]);
            let bytes = std::fs::read(dir.join(path)).unwrap();
            let got = classify(path.as_bytes(), &bytes).is_some();
            assert_eq!(got, class == "generated", "{path}");
            seen += 1;
        }
        assert_eq!(seen, 15);
    }
}
