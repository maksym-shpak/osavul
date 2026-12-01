//! Методика `ts-loc` версії 2: кількість різних фізичних рядків, яких торкається хоча б
//! один токен коду (NCLOC). Коментарі, пробіли, BOM і shebang токенів коду не дають;
//! лексичний контекст (рядки, шаблони, регулярні вирази) визначає парсер.
//! Зміна правил підрахунку потребує нової версії.

use std::collections::HashMap;

use oxc_ast::ast::{
    JSXAttribute, JSXAttributeValue, JSXExpression, JSXExpressionContainer, JSXText,
};
use oxc_ast_visit::{Visit, walk};

use crate::ts_source::{ScoreError, line_of, line_starts, with_parsed};

/// Синтаксичні межі JSX, які токени самі не розрізняють.
#[derive(Default)]
struct Jsx {
    /// Початок токена → кінець токена: текст і лапкований атрибут, де рядок рахується
    /// лише за непробільного вмісту.
    text: HashMap<usize, usize>,
    /// Зсуви дужок контейнера `{/* ... */}`: самі дужки коду не дають.
    wrappers: Vec<usize>,
    /// Порожні контейнери `{...}`: дужки пропускаються, лише якщо всередині є коментар.
    empty: Vec<(usize, usize)>,
}

impl<'a> Visit<'a> for Jsx {
    fn visit_jsx_text(&mut self, it: &JSXText<'a>) {
        self.text
            .insert(it.span.start as usize, it.span.end as usize);
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        if let Some(JSXAttributeValue::StringLiteral(s)) = &it.value {
            self.text.insert(s.span.start as usize, s.span.end as usize);
        }
        walk::walk_jsx_attribute(self, it);
    }

    fn visit_jsx_expression_container(&mut self, it: &JSXExpressionContainer<'a>) {
        if matches!(it.expression, JSXExpression::EmptyExpression(_)) {
            self.empty
                .push((it.span.start as usize, it.span.end as usize));
        }
        walk::walk_jsx_expression_container(self, it);
    }
}

/// Бал файла за його шляхом (режим `.tsx`/`.d.ts`) і сирим вмістом.
pub fn score(path: &[u8], content: &[u8]) -> Result<u64, ScoreError> {
    with_parsed(path, content, |text, program, tokens| {
        let mut jsx = Jsx::default();
        jsx.visit_program(program);
        for &(from, to) in &jsx.empty {
            let has_comment = program
                .comments
                .iter()
                .any(|c| c.span.start as usize >= from && c.span.end as usize <= to);
            if has_comment {
                jsx.wrappers.push(from);
                jsx.wrappers.push(to - 1);
            }
        }
        let starts = line_starts(text);
        let mut counted = 0u64;
        // Останній уже врахований рядок; токени йдуть у порядку джерела.
        let mut last: Option<usize> = None;
        let mut mark = |line: usize, counted: &mut u64| {
            if last.is_none_or(|l| line > l) {
                *counted += 1;
                last = Some(line);
            }
        };
        for token in tokens {
            let (start, end) = (token.start() as usize, token.end() as usize);
            if end <= start || jsx.wrappers.contains(&start) {
                continue;
            }
            let first = line_of(&starts, start);
            let final_line = line_of(&starts, end - 1);
            if jsx.text.get(&start) == Some(&end) {
                // Кожен фізичний рядок перевіряється окремо: порожні й пробільні пропускаються.
                for line in first..=final_line {
                    let from = start.max(starts[line]);
                    let to = starts.get(line + 1).map_or(end, |&n| n.min(end));
                    if text[from..to].chars().any(|c| !c.is_whitespace()) {
                        mark(line, &mut counted);
                    }
                }
            } else {
                for line in first..=final_line {
                    mark(line, &mut counted);
                }
            }
        }
        counted
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(src: &str) -> Result<u64, ScoreError> {
        score(b"a.ts", src.as_bytes())
    }

    #[test]
    fn empty_and_comment_only_files_are_zero() {
        for src in [
            "",
            "\n\n",
            "  \t\n \n",
            "// a\n/* b\n\n c */\n/** d\n * e\n */",
            "\u{feff}",
            "\u{feff}// a",
            "#!/usr/bin/env node\n",
        ] {
            assert_eq!(loc(src), Ok(0), "{src:?}");
        }
    }

    #[test]
    fn code_lines_blank_lines_and_bom_shebang() {
        assert_eq!(loc("let a = 1;\n\n\nlet b = 2;\n"), Ok(2));
        assert_eq!(loc("\u{feff}let a = 1;\n"), Ok(1));
        assert_eq!(loc("#!/usr/bin/env node\nlet a = 1;\n"), Ok(1));
        assert_eq!(loc("\u{feff}// c\n\nlet a = é;\nlet b;"), Ok(2));
    }

    #[test]
    fn several_tokens_on_one_line_count_once_and_punctuation_counts() {
        assert_eq!(loc("let a = 1; let b = 2; f(a, b);"), Ok(1));
        assert_eq!(loc("function f()\n{\n}\n"), Ok(3));
        assert_eq!(loc("f(\n)\n;\n"), Ok(3));
    }

    #[test]
    fn comments_share_lines_with_code() {
        assert_eq!(loc("let a = 1; // c\n"), Ok(1));
        assert_eq!(loc("/* c */ let a = 1;\n"), Ok(1));
        assert_eq!(loc("let a = /* c */ 1;\n"), Ok(1));
        assert_eq!(loc("/* a\n b */ let a = 1;\n"), Ok(1));
        assert_eq!(loc("let a = 1; /* a\n b\n c */\n"), Ok(1));
        assert_eq!(loc("let a = 1; /* a\n b */ let b = 2;\n"), Ok(2));
        assert_eq!(loc("/**\n * doc\n */\nlet a;\n"), Ok(1));
        assert_eq!(loc("let a;\n// x\n/* y */\nlet b;\n"), Ok(2));
    }

    // Виявляє читання маркера коментаря всередині літерала як коментаря: рядки коду зникли б
    // із балу.
    #[test]
    fn comment_markers_inside_literals_are_code() {
        assert_eq!(loc("let a = \"//\";\nlet b = '/*';\n"), Ok(2));
        assert_eq!(loc("let a = `//`;\nlet b = `/*`;\n"), Ok(2));
        assert_eq!(loc("let a = /\\/\\//;\nlet b = /[/*]/;\n"), Ok(2));
        // Хибне читання `/*` у рядку «з'їло» б наступні рядки.
        assert_eq!(loc("let a = \"/*\";\nlet b = 1;\nlet c = \"*/\";\n"), Ok(3));
        assert_eq!(loc("let a = `/*`;\nlet b = 1;\nlet c = `*/`;\n"), Ok(3));
    }

    #[test]
    fn multiline_tokens_cover_all_lines() {
        assert_eq!(loc("let a = `x\n\ny`;\n"), Ok(3));
        assert_eq!(
            loc("let a = `x\n// not comment\n/* nor this */\ny`;\n"),
            Ok(4)
        );
        assert_eq!(loc("let a = 'x\\\n\\\ny';\n"), Ok(3));
        assert_eq!(loc("let a = 'x\\\n// z\\\ny';\n"), Ok(3));
    }

    #[test]
    fn template_substitution_uses_code_and_comment_rules() {
        assert_eq!(loc("let a = `x${\n// c\n1\n}y`;\n"), Ok(3));
        assert_eq!(loc("let a = `x${\n/* c\n d */\n1}y`;\n"), Ok(2));
        assert_eq!(loc("let a = `x${1 /* c */}y`;\n"), Ok(1));
        assert_eq!(loc("let a = `x${\n1\n// c\n}`;\n"), Ok(3));
    }

    #[test]
    fn line_terminators() {
        for t in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
            assert_eq!(
                loc(&format!("let a;{t}{t}let b;{t}// c{t}let c;")),
                Ok(3),
                "{t:?}"
            );
            assert_eq!(loc(&format!("// c{t}let a;{t}")), Ok(1), "{t:?}");
            assert_eq!(loc(&format!("let a = `x{t}{t}y`;")), Ok(3), "{t:?}");
        }
        // CRLF — один кінець, а не два.
        assert_eq!(loc("let a;\r\n\r\nlet b;\r\n"), Ok(2));
        assert_eq!(loc("let a = `x\r\ny`;\r\nlet b;"), Ok(3));
        assert_eq!(loc("let a;\r\n// c\r\nlet b;"), Ok(2));
        // Одинокий CR і LF поруч дають окремі кінці.
        assert_eq!(loc("let a;\n\rlet b;"), Ok(2));
    }

    #[test]
    fn multibyte_text_keeps_offsets_aligned() {
        assert_eq!(
            loc("let s = \"日本語\"; let t = \"é\";\n// ü\nlet u;\n"),
            Ok(2)
        );
        assert_eq!(loc("\u{feff}let s = \"😀\";\n// x\nlet t;\n"), Ok(2));
    }

    #[test]
    fn last_line_without_terminator_counts() {
        assert_eq!(loc("let a;"), Ok(1));
        assert_eq!(loc("let a;\nlet b;"), Ok(2));
    }

    #[test]
    fn declarations_are_code() {
        let src = "import { a } from 'a';\ninterface I {\n  x: number;\n}\ntype T = I | null;\ndeclare const c: T;\n";
        assert_eq!(loc(src), Ok(6));
        assert_eq!(
            score(
                b"a.d.ts",
                b"declare function f(): void;\n// c\ndeclare const x: number;\n"
            ),
            Ok(2)
        );
    }

    #[test]
    fn errors_give_no_partial_score() {
        assert_eq!(
            score(b"a.ts", b"let a;\n\xff"),
            Err(ScoreError::InvalidUtf8)
        );
        assert_eq!(
            score(b"a.ts", b"let a = 1;\nlet b = 2;\nfunction ("),
            Err(ScoreError::Syntax)
        );
        assert_eq!(
            score(b"a.ts", b"\xef\xbb\xbflet a;\nlet = = ;\n"),
            Err(ScoreError::Syntax)
        );
        // Синтаксична діагностика за відновленого дерева.
        assert_eq!(loc("let a = 1;\nlet a = ;\n"), Err(ScoreError::Syntax));
    }

    #[test]
    fn corpus_matches_expected_tsv() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ts-loc");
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
        assert_eq!(rows, 4);
    }

    fn tsx(src: &str) -> Result<u64, ScoreError> {
        score(b"a.tsx", src.as_bytes())
    }

    const VIEW: &str = "function View() {\n  const props = a || {};\n  return (\n    <>\n      <Box {...props}>\n        Перший\n\n        Другий\n        {/* примітка\n            продовження */}\n        {cond && <X/>}\n        {items.map(x => x.ok ? <A/> : <B/>)}\n      </Box>\n    </>\n  );\n}";

    #[test]
    fn jsx_example_counts_13_lines() {
        assert_eq!(tsx(VIEW), Ok(13));
        assert_eq!(tsx(&VIEW.replace("Перший\n\n", "Перший\n   \n")), Ok(13));
        assert_eq!(tsx(&VIEW.replace('\n', "\r\n")), Ok(13));
    }

    #[test]
    fn jsx_comment_containers() {
        assert_eq!(tsx("const a = (\n  <A>\n    {/* c */}\n  </A>\n);"), Ok(4));
        assert_eq!(
            tsx("const a = (\n  <A>\n    {/* c */} <B/>\n  </A>\n);"),
            Ok(5)
        );
        assert_eq!(
            tsx("const a = (\n  <A>\n    {/* c\n */}\n  </A>\n);"),
            Ok(4)
        );
        assert_eq!(
            tsx("const a = (\n  <A>\n    {/* c */}\n  </A>\n);\n"),
            Ok(4)
        );
    }

    #[test]
    fn jsx_empty_container_without_comment_counts_braces() {
        assert_eq!(
            tsx("const a = (\n  <>\n    {}\n    {/* note */}\n  </>\n);"),
            Ok(5)
        );
    }

    #[test]
    fn jsx_multiline_text_and_quoted_attribute() {
        assert_eq!(tsx("const a = <A>\n  x\n\n  y\n</A>;"), Ok(4));
        assert_eq!(tsx("const a = <A b=\"x\n\n  y\n\">t</A>;"), Ok(3));
        assert_eq!(tsx("const a = <A b=\"x\n\n  y\n\" />;"), Ok(3));
    }

    #[test]
    fn jsx_template_literal_keeps_all_lines() {
        assert_eq!(tsx("const a = <A b={`x\n\ny`} />;"), Ok(3));
    }
}
