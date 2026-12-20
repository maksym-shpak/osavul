//! Спільна класифікація ключів: належність до коду за точним байтовим суфіксом (з крапкою,
//! з урахуванням регістру), мова аналізатора, режим парсера й можливості конкретного виміру.
//! Вміст файла не використовується. Закритий перелік пояснює ADR-0010.

/// Закритий перелік суфіксів коду першої версії. Підтримка аналізу — окреме питання.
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

/// Усі суфікси TypeScript і JavaScript у порядку публікації.
pub const TS_JS_SUFFIXES: [&str; 8] =
    [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];

/// Суфікси вимірів з підтримкою сімейства JS/TS і Rust у порядку публікації.
pub const FAMILY_SUFFIXES: [&str; 9] = [
    ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".rs",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Rust,
    TypeScript,
    JavaScript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Parser {
    Rust,
    Ts,
    Tsx,
    Dts,
    /// `.js`, `.jsx`: JavaScript з JSX, script чи модуль за синтаксисом (`unambiguous`).
    Js,
    /// `.mjs`: ES-модуль без JSX.
    Mjs,
    /// `.cjs`: CommonJS без JSX.
    Cjs,
    Mts,
    Cts,
    DMts,
    DCts,
}

impl Parser {
    pub fn lang(self) -> Lang {
        match self {
            Parser::Rust => Lang::Rust,
            Parser::Ts
            | Parser::Tsx
            | Parser::Dts
            | Parser::Mts
            | Parser::Cts
            | Parser::DMts
            | Parser::DCts => Lang::TypeScript,
            Parser::Js | Parser::Mjs | Parser::Cjs => Lang::JavaScript,
        }
    }

    /// Чи підключено режим до вимірів. Нові режими вмикаються разом із командами; до того
    /// опубліковані контракти не змінюються.
    pub fn connected(self) -> bool {
        matches!(self, Parser::Rust | Parser::Ts | Parser::Tsx | Parser::Dts)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
pub fn code_suffix(key: &[u8]) -> Option<&'static str> {
    CODE_SUFFIXES
        .iter()
        .copied()
        .find(|s| key.ends_with(s.as_bytes()))
}

/// Режим парсера; `None` для коду без аналізатора й для не-коду.
pub fn parser_of(key: &[u8]) -> Option<Parser> {
    // Закінчення декларацій мають перевагу над простими.
    const TABLE: [(&[u8], Parser); 11] = [
        (b".d.mts", Parser::DMts),
        (b".d.cts", Parser::DCts),
        (b".d.ts", Parser::Dts),
        (b".tsx", Parser::Tsx),
        (b".ts", Parser::Ts),
        (b".mts", Parser::Mts),
        (b".cts", Parser::Cts),
        (b".rs", Parser::Rust),
        (b".jsx", Parser::Js),
        (b".js", Parser::Js),
        (b".mjs", Parser::Mjs),
    ];
    if key.ends_with(b".cjs") {
        return Some(Parser::Cjs);
    }
    TABLE
        .iter()
        .find(|(s, _)| key.ends_with(s))
        .map(|&(_, p)| p)
}

pub fn language_of(key: &[u8]) -> Option<Lang> {
    parser_of(key).map(Parser::lang)
}

/// Режим лише для вже підключених до вимірів ключів.
pub fn connected_parser_of(key: &[u8]) -> Option<Parser> {
    parser_of(key).filter(|p| p.connected())
}

/// Мова лише для підключених режимів: спільна межа підтримки команд на проміжних кроках.
pub fn connected_language_of(key: &[u8]) -> Option<Lang> {
    connected_parser_of(key).map(Parser::lang)
}

/// Виміри складності, функцій, дублювання, покриття і рейтингу вже підтримують весь реєстр режимів; решта вимірів підключається разом
/// зі своїми командами.
fn covers_family(measure: Measure) -> bool {
    matches!(
        measure,
        Measure::Cyclomatic
            | Measure::Cognitive
            | Measure::Loc
            | Measure::Functions
            | Measure::Duplication
            | Measure::Coverage
            | Measure::Hotspots
    )
}

/// Мови виміру в порядку публікації.
pub fn languages(measure: Measure) -> &'static [Lang] {
    if covers_family(measure) {
        &[Lang::TypeScript, Lang::JavaScript, Lang::Rust]
    } else {
        &[Lang::TypeScript, Lang::Rust]
    }
}

/// Суфікси виміру в порядку публікації: залежать лише від можливостей виміру.
pub fn suffixes(measure: Measure) -> &'static [&'static str] {
    match languages(measure) {
        [Lang::TypeScript, Lang::JavaScript, Lang::Rust] => &FAMILY_SUFFIXES,
        [Lang::TypeScript, Lang::Rust] => &SUPPORTED_SUFFIXES,
        [Lang::TypeScript] => &TS_SUFFIXES,
        _ => &[".rs"],
    }
}

pub fn supports(measure: Measure, key: &[u8]) -> bool {
    let lang = if covers_family(measure) {
        language_of(key)
    } else {
        connected_language_of(key)
    };
    lang.is_some_and(|l| languages(measure).contains(&l))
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
        for key in ["a.py", "a.TS", "a.RS", "a.d.TS", "a.MJS", "a.md", "a.mtsx"] {
            assert_eq!(parser_of(key.as_bytes()), None, "{key}");
            assert_eq!(language_of(key.as_bytes()), None, "{key}");
        }
        for (key, parser, lang) in [
            ("a.mts", Parser::Mts, Lang::TypeScript),
            ("a.cts", Parser::Cts, Lang::TypeScript),
            ("a.d.mts", Parser::DMts, Lang::TypeScript),
            ("a.d.cts", Parser::DCts, Lang::TypeScript),
            ("a.js", Parser::Js, Lang::JavaScript),
            ("a.jsx", Parser::Js, Lang::JavaScript),
            ("a.mjs", Parser::Mjs, Lang::JavaScript),
            ("a.cjs", Parser::Cjs, Lang::JavaScript),
            ("a.d.js", Parser::Js, Lang::JavaScript),
        ] {
            assert_eq!(parser_of(key.as_bytes()), Some(parser), "{key}");
            assert_eq!(language_of(key.as_bytes()), Some(lang), "{key}");
        }
        assert_eq!(parser_of(b"\xff/a.d.mts"), Some(Parser::DMts));
        assert_eq!(language_of(b"a.d.ts"), Some(Lang::TypeScript));
        assert_eq!(language_of(b"a.rs"), Some(Lang::Rust));
    }

    #[test]
    fn complexity_measures_cover_the_whole_family() {
        for m in [
            Measure::Cyclomatic,
            Measure::Cognitive,
            Measure::Loc,
            Measure::Functions,
        ] {
            assert_eq!(suffixes(m), FAMILY_SUFFIXES);
            assert_eq!(
                languages(m),
                [Lang::TypeScript, Lang::JavaScript, Lang::Rust]
            );
            for key in [
                "a.js", "a.jsx", "a.mjs", "a.cjs", "a.mts", "a.cts", "a.d.mts", "a.d.cts", "a.ts",
                "a.rs",
            ] {
                assert!(supports(m, key.as_bytes()), "{m:?} {key}");
            }
            for key in ["a.py", "a.go", "a.JS", "a.mtsx"] {
                assert!(!supports(m, key.as_bytes()), "{m:?} {key}");
            }
        }
    }

    #[test]
    fn capabilities_are_independent_of_input_and_ordered() {
        for m in ALL.into_iter().filter(|m| !covers_family(*m)) {
            assert_eq!(suffixes(m), [".ts", ".tsx", ".rs"], "{m:?}");
            assert_eq!(languages(m), [Lang::TypeScript, Lang::Rust]);
            for key in ["a.ts", "a.d.ts", "a.tsx", "a.rs"] {
                assert!(supports(m, key.as_bytes()), "{m:?} {key}");
            }
            // Нові режими розпізнаються, але вимір їх ще не підтримує.
            for key in [
                "a.js", "a.jsx", "a.mjs", "a.cjs", "a.mts", "a.d.cts", "a.py", "a.go",
            ] {
                assert!(!supports(m, key.as_bytes()), "{m:?} {key}");
            }
        }
    }
}
