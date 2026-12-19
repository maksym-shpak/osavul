//! Спільна класифікація ключів: належність до коду за точним байтовим суфіксом (з крапкою,
//! з урахуванням регістру), мова аналізатора, режим парсера й можливості конкретного виміру.
//! Вміст файла не використовується. Закритий перелік пояснює ADR-0010.

/// Закритий перелік суфіксів коду першої версії. Підтримка аналізу — окреме питання.
#[allow(dead_code)] // споживачі зʼявляються в наступних частинах: облік пропусків і решта вимірів
pub const CODE_SUFFIXES: [&str; 47] = [
    ".ts", ".tsx", ".rs", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".py", ".tf", ".go",
    ".css", ".scss", ".sass", ".less", ".sh", ".bash", ".zsh", ".fish", ".ps1", ".bat", ".cmd",
    ".c", ".h", ".cc", ".cpp", ".cxx", ".hh", ".hpp", ".hxx", ".cs", ".java", ".kt", ".kts",
    ".scala", ".swift", ".rb", ".php", ".lua", ".pl", ".dart", ".ex", ".exs", ".vue", ".svelte",
    ".sql",
];

/// Суфікси TypeScript у порядку публікації.
pub const TS_SUFFIXES: [&str; 2] = [".ts", ".tsx"];

/// Суфікси, які підтримує кожен із нинішніх вимірів, у порядку публікації.
pub const SUPPORTED_SUFFIXES: [&str; 3] = [".ts", ".tsx", ".rs"];

/// Мова аналізатора.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Rust,
    TypeScript,
}

/// Режим парсера одного ключа.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Parser {
    Rust,
    Ts,
    Tsx,
    Dts,
}

impl Parser {
    pub fn lang(self) -> Lang {
        match self {
            Parser::Rust => Lang::Rust,
            Parser::Ts | Parser::Tsx | Parser::Dts => Lang::TypeScript,
        }
    }
}

/// Вимір, можливості якого запитуються.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // споживачі зʼявляються в наступних частинах: облік пропусків і решта вимірів
pub enum Measure {
    Cyclomatic,
    Cognitive,
    Loc,
    Functions,
    Duplication,
    Coverage,
    Hotspots,
}

/// Суфікс коду з переліку, якщо ключ закінчується ним байт у байт. Жоден суфікс переліку не є
/// закінченням іншого, тож результат однозначний.
#[allow(dead_code)] // споживачі зʼявляються в наступних частинах: облік пропусків і решта вимірів
pub fn code_suffix(key: &[u8]) -> Option<&'static str> {
    CODE_SUFFIXES
        .iter()
        .copied()
        .find(|s| key.ends_with(s.as_bytes()))
}

/// Режим парсера; `None` для коду без аналізатора й для не-коду.
pub fn parser_of(key: &[u8]) -> Option<Parser> {
    if key.ends_with(b".rs") {
        Some(Parser::Rust)
    } else if key.ends_with(b".tsx") {
        Some(Parser::Tsx)
    } else if key.ends_with(b".d.ts") {
        Some(Parser::Dts)
    } else if key.ends_with(b".ts") {
        Some(Parser::Ts)
    } else {
        None
    }
}

/// Мова аналізатора для ключа.
pub fn language_of(key: &[u8]) -> Option<Lang> {
    parser_of(key).map(Parser::lang)
}

/// Мови виміру в порядку публікації.
pub fn languages(_measure: Measure) -> &'static [Lang] {
    &[Lang::TypeScript, Lang::Rust]
}

/// Суфікси виміру в порядку публікації: залежать лише від можливостей виміру.
pub fn suffixes(measure: Measure) -> &'static [&'static str] {
    match languages(measure) {
        [Lang::TypeScript, Lang::Rust] => &SUPPORTED_SUFFIXES,
        [Lang::TypeScript] => &TS_SUFFIXES,
        _ => &[".rs"],
    }
}

/// Чи вимірює `measure` цей ключ.
pub fn supports(measure: Measure, key: &[u8]) -> bool {
    language_of(key).is_some_and(|l| languages(measure).contains(&l))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Measure; 7] = [
        Measure::Cyclomatic,
        Measure::Cognitive,
        Measure::Loc,
        Measure::Functions,
        Measure::Duplication,
        Measure::Coverage,
        Measure::Hotspots,
    ];

    #[test]
    fn registry_lists_the_agreed_closed_set() {
        let agreed = "ts tsx rs js jsx mjs cjs mts cts py tf go css scss sass less sh bash zsh \
            fish ps1 bat cmd c h cc cpp cxx hh hpp hxx cs java kt kts scala swift rb php lua pl \
            dart ex exs vue svelte sql";
        let want: Vec<String> = agreed.split_whitespace().map(|s| format!(".{s}")).collect();
        assert_eq!(CODE_SUFFIXES.to_vec(), want);
    }

    #[test]
    fn suffixes_are_exact_and_case_sensitive() {
        for s in CODE_SUFFIXES {
            for key in [format!("a{s}"), format!("x/y z{s}"), s.to_string()] {
                assert_eq!(code_suffix(key.as_bytes()), Some(s), "{key}");
            }
            let matching = CODE_SUFFIXES
                .iter()
                .filter(|o| s.as_bytes().ends_with(o.as_bytes()))
                .count();
            assert_eq!(matching, 1, "{s} збігається з іншим суфіксом");
            let upper = format!("a{}", s.to_uppercase());
            assert_eq!(code_suffix(upper.as_bytes()), None, "{upper}");
            let tail = format!("a{s}~");
            assert_eq!(code_suffix(tail.as_bytes()), None, "{tail}");
            let nodot = format!("a{}", &s[1..]);
            assert_eq!(code_suffix(nodot.as_bytes()), None, "{nodot}");
        }
        assert_eq!(code_suffix(b"a.d.ts"), Some(".ts"));
        assert_eq!(code_suffix(b"a.tf.json"), None);
        for key in [
            "a.hcl",
            "a.tfvars",
            "a.md",
            "a.png",
            "a.json",
            "a.yml",
            "a.toml",
            "a.txt",
            "a.xyz",
            "Makefile",
            "a.TS",
            "a.PY",
            "a.Rs",
            "a.tsx.bak",
            "ts",
            "",
        ] {
            assert_eq!(code_suffix(key.as_bytes()), None, "{key}");
        }
    }

    #[test]
    fn non_utf8_prefix_keeps_the_suffix() {
        assert_eq!(code_suffix(b"\xff\xfe/a.py"), Some(".py"));
        assert_eq!(code_suffix(b"\xffa.ts"), Some(".ts"));
        assert_eq!(parser_of(b"\xff/a.d.ts"), Some(Parser::Dts));
        assert_eq!(code_suffix(b"a.p\xffy"), None);
    }

    #[test]
    fn modes_follow_the_exact_key() {
        assert_eq!(parser_of(b"a.ts"), Some(Parser::Ts));
        assert_eq!(parser_of(b"a.d.ts"), Some(Parser::Dts));
        assert_eq!(parser_of(b"a.tsx"), Some(Parser::Tsx));
        assert_eq!(parser_of(b"a.d.tsx"), Some(Parser::Tsx));
        assert_eq!(parser_of(b"a.rs"), Some(Parser::Rust));
        for key in [
            "a.mts", "a.cts", "a.js", "a.py", "a.TS", "a.RS", "a.d.TS", "a.md",
        ] {
            assert_eq!(parser_of(key.as_bytes()), None, "{key}");
            assert_eq!(language_of(key.as_bytes()), None, "{key}");
        }
        assert_eq!(language_of(b"a.d.ts"), Some(Lang::TypeScript));
        assert_eq!(language_of(b"a.rs"), Some(Lang::Rust));
    }

    #[test]
    fn capabilities_are_independent_of_input_and_ordered() {
        for m in ALL {
            assert_eq!(suffixes(m), [".ts", ".tsx", ".rs"], "{m:?}");
            assert_eq!(languages(m), [Lang::TypeScript, Lang::Rust]);
            for key in ["a.ts", "a.d.ts", "a.tsx", "a.rs"] {
                assert!(supports(m, key.as_bytes()), "{m:?} {key}");
            }
            for key in ["a.js", "a.py", "a.tf", "a.mts", "a.go", "a.md"] {
                assert!(!supports(m, key.as_bytes()), "{m:?} {key}");
            }
        }
    }
}
