//! Докази про тести: розбір і сувора валідація артефакту виміру v1 у пам'яті. Збір даних і запуск
//! досліджуваного коду поза модулем; невалідний документ відхиляється цілком.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Pass,
    Fail,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub test_id: String,
    pub outcome: Outcome,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Witness {
    pub id: String,
    pub original: Outcome,
    pub variant: Outcome,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    pub id: String,
    pub results: Vec<Observation>,
    #[serde(default)]
    pub witness: Option<Witness>,
}

/// Версію перевіряє окремий крок, тому тут це довільне значення.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawArtifact {
    version: serde_json::Value,
    base_revision: String,
    tests: Vec<String>,
    original: Vec<Observation>,
    variants: Vec<Variant>,
}

/// Валідований артефакт v1: усі ідентифікатори унікальні, кожна пара тест–сторона має не більше
/// одного результату.
#[derive(Debug)]
pub struct Artifact {
    pub base_revision: String,
    pub tests: Vec<String>,
    pub original: Vec<Observation>,
    pub variants: Vec<Variant>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Side {
    Original,
    Variant(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Syntax,
    UnsupportedVersion,
    Structure,
    UnknownField,
    DuplicateField,
    InvalidOutcome,
    EmptyIdentifier,
    EmptyTests,
    DuplicateTest,
    DuplicateVariant,
    UndeclaredTest,
    DuplicateObservation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    /// Позиція `рядок:стовпець` для розбору або шлях до елемента документа.
    pub location: String,
    pub test_id: Option<String>,
    pub side: Option<Side>,
    pub detail: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} at {}: {}", self.kind, self.location, self.detail)
    }
}

impl Error {
    fn at(kind: ErrorKind, location: impl Into<String>, detail: impl Into<String>) -> Self {
        Error {
            kind,
            location: location.into(),
            test_id: None,
            side: None,
            detail: detail.into(),
        }
    }
}

#[derive(Deserialize)]
struct VersionProbe {
    #[serde(default)]
    version: Option<serde_json::Value>,
}

fn from_serde(e: &serde_json::Error, bytes: &[u8]) -> Error {
    use serde_json::error::Category;
    let location = format!("{}:{}", e.line(), e.column());
    let msg = e.to_string();
    let kind = match e.classify() {
        // Типові помилки значень serde_json подекуди позначає як Syntax, тому синтаксис
        // підтверджує окремий розбір без схеми.
        Category::Io | Category::Eof => ErrorKind::Syntax,
        Category::Syntax if serde_json::from_slice::<serde::de::IgnoredAny>(bytes).is_err() => {
            ErrorKind::Syntax
        }
        Category::Syntax | Category::Data => {
            if msg.starts_with("duplicate field") {
                ErrorKind::DuplicateField
            } else if msg.starts_with("unknown field") {
                ErrorKind::UnknownField
            } else if msg.starts_with("unknown variant") {
                ErrorKind::InvalidOutcome
            } else {
                ErrorKind::Structure
            }
        }
    };
    // Непідтримувана версія важливіша за структурні розбіжності іншої версії.
    if kind != ErrorKind::Syntax
        && let Ok(probe) = serde_json::from_slice::<VersionProbe>(bytes)
        && let Some(v) = probe.version
        && !is_v1(&v)
    {
        return unsupported(&v);
    }
    Error::at(kind, location, msg)
}

fn is_v1(v: &serde_json::Value) -> bool {
    v.as_u64() == Some(1)
}

fn unsupported(v: &serde_json::Value) -> Error {
    Error::at(
        ErrorKind::UnsupportedVersion,
        "version",
        format!("підтримується лише ціле 1, отримано {v}"),
    )
}

fn non_empty(value: &str, location: &str) -> Result<(), Error> {
    if value.is_empty() {
        Err(Error::at(
            ErrorKind::EmptyIdentifier,
            location,
            "порожній ідентифікатор",
        ))
    } else {
        Ok(())
    }
}

/// Розбирає й перевіряє весь документ; часткового результату немає.
pub fn validate(bytes: &[u8]) -> Result<Artifact, Error> {
    let raw: RawArtifact = serde_json::from_slice(bytes).map_err(|e| from_serde(&e, bytes))?;
    if !is_v1(&raw.version) {
        return Err(unsupported(&raw.version));
    }
    non_empty(&raw.base_revision, "base_revision")?;
    if raw.tests.is_empty() {
        return Err(Error::at(
            ErrorKind::EmptyTests,
            "tests",
            "порожній набір тестів",
        ));
    }
    let mut declared = HashSet::new();
    for (i, t) in raw.tests.iter().enumerate() {
        let loc = format!("tests[{i}]");
        non_empty(t, &loc)?;
        if !declared.insert(t.as_str()) {
            let mut e = Error::at(ErrorKind::DuplicateTest, loc, format!("повтор тесту {t}"));
            e.test_id = Some(t.clone());
            return Err(e);
        }
    }
    check_results(&raw.original, &declared, "original", Side::Original)?;
    let mut ids = HashSet::new();
    for (i, v) in raw.variants.iter().enumerate() {
        let loc = format!("variants[{i}]");
        non_empty(&v.id, &format!("{loc}.id"))?;
        if !ids.insert(v.id.as_str()) {
            return Err(Error::at(
                ErrorKind::DuplicateVariant,
                format!("{loc}.id"),
                format!("повтор варіанта {}", v.id),
            ));
        }
        check_results(
            &v.results,
            &declared,
            &format!("{loc}.results"),
            Side::Variant(v.id.clone()),
        )?;
        if let Some(w) = &v.witness {
            non_empty(&w.id, &format!("{loc}.witness.id"))?;
        }
    }
    Ok(Artifact {
        base_revision: raw.base_revision,
        tests: raw.tests,
        original: raw.original,
        variants: raw.variants,
    })
}

fn check_results(
    results: &[Observation],
    declared: &HashSet<&str>,
    path: &str,
    side: Side,
) -> Result<(), Error> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (i, r) in results.iter().enumerate() {
        let loc = format!("{path}[{i}]");
        non_empty(&r.test_id, &format!("{loc}.test_id"))?;
        if !declared.contains(r.test_id.as_str()) {
            let mut e = Error::at(
                ErrorKind::UndeclaredTest,
                loc,
                format!("тест {} не оголошено в tests", r.test_id),
            );
            e.test_id = Some(r.test_id.clone());
            e.side = Some(side);
            return Err(e);
        }
        if let Some(first) = seen.insert(r.test_id.as_str(), i) {
            let mut e = Error::at(
                ErrorKind::DuplicateObservation,
                loc,
                format!(
                    "повтор результату тесту {} (перший запис: {first})",
                    r.test_id
                ),
            );
            e.test_id = Some(r.test_id.clone());
            e.side = Some(side);
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPLETE: &[u8] = include_bytes!("../tests/fixtures/test-evidence/complete.json");
    const CONFLICT: &[u8] = include_bytes!("../tests/fixtures/test-evidence/conflicting-pair.json");

    fn err(input: &str) -> Error {
        validate(input.as_bytes()).expect_err("очікувалась помилка")
    }

    fn kind(input: &str) -> ErrorKind {
        err(input).kind
    }

    /// Мінімальний валідний документ із підстановками для граничних прикладів.
    fn doc(tests: &str, original: &str, variants: &str) -> String {
        format!(
            r#"{{"version":1,"base_revision":"r","tests":{tests},"original":{original},"variants":{variants}}}"#
        )
    }

    #[test]
    fn base_artifact_is_accepted() {
        let a = validate(COMPLETE).expect("валідний");
        assert_eq!(a.base_revision, "rev-1");
        assert_eq!(a.tests, ["A", "B"]);
        assert_eq!(a.original.len(), 2);
        assert_eq!(a.variants.len(), 2);
        assert_eq!(a.variants[0].results[0].outcome, Outcome::Fail);
        let w = a.variants[1].witness.as_ref().expect("свідок");
        assert_eq!(
            (w.id.as_str(), w.original, w.variant),
            ("w2", Outcome::Pass, Outcome::Fail)
        );
    }

    #[test]
    fn conflicting_pair_rejects_whole_artifact() {
        let e = validate(CONFLICT).expect_err("конфлікт");
        assert_eq!(e.kind, ErrorKind::DuplicateObservation);
        assert_eq!(e.test_id.as_deref(), Some("A"));
        assert_eq!(e.side, Some(Side::Variant("v1".into())));
    }

    #[test]
    fn identical_repeat_is_also_error() {
        let e = err(&doc(
            r#"["A"]"#,
            "[]",
            r#"[{"id":"v","results":[{"test_id":"A","outcome":"pass"},{"test_id":"A","outcome":"pass"}]}]"#,
        ));
        assert_eq!(e.kind, ErrorKind::DuplicateObservation);
    }

    #[test]
    fn original_repeat_names_test_and_original_side() {
        let e = err(&doc(
            r#"["A"]"#,
            r#"[{"test_id":"A","outcome":"pass"},{"test_id":"A","outcome":"fail"}]"#,
            "[]",
        ));
        assert_eq!(e.kind, ErrorKind::DuplicateObservation);
        assert_eq!(e.test_id.as_deref(), Some("A"));
        assert_eq!(e.side, Some(Side::Original));
    }

    #[test]
    fn same_test_on_different_sides_is_fine() {
        let ok = doc(
            r#"["A"]"#,
            r#"[{"test_id":"A","outcome":"pass"}]"#,
            r#"[{"id":"v","results":[{"test_id":"A","outcome":"fail"}]},{"id":"u","results":[{"test_id":"A","outcome":"pass"}]}]"#,
        );
        validate(ok.as_bytes()).expect("валідний");
    }

    #[test]
    fn syntax_error_has_position() {
        let e = err("{\n  \"version\": ");
        assert_eq!(e.kind, ErrorKind::Syntax);
        assert_eq!(e.location, "2:13");
    }

    #[test]
    fn version_must_be_integer_one() {
        for v in ["2", "0", "1.0", "\"1\"", "null"] {
            let s = format!(
                r#"{{"version":{v},"base_revision":"r","tests":["A"],"original":[],"variants":[]}}"#
            );
            assert_eq!(kind(&s), ErrorKind::UnsupportedVersion, "{v}");
        }
        // Інша версія з відмінною структурою теж повідомляє про версію.
        assert_eq!(
            kind(r#"{"version":2,"x":1}"#),
            ErrorKind::UnsupportedVersion
        );
    }

    #[test]
    fn missing_and_mistyped_fields_are_structure_errors() {
        assert_eq!(kind(r#"{"version":1}"#), ErrorKind::Structure);
        assert_eq!(kind("[]"), ErrorKind::Structure);
        assert_eq!(kind(&doc(r#""A""#, "[]", "[]")), ErrorKind::Structure);
        assert_eq!(kind(&doc(r#"[1]"#, "[]", "[]")), ErrorKind::Structure);
        assert_eq!(
            kind(&doc(r#"["A"]"#, "[{\"test_id\":\"A\"}]", "[]")),
            ErrorKind::Structure
        );
        assert_eq!(
            kind(&doc(r#"["A"]"#, "[]", r#"[{"id":"v"}]"#)),
            ErrorKind::Structure
        );
        let no_rev = r#"{"version":1,"tests":["A"],"original":[],"variants":[]}"#;
        assert_eq!(kind(no_rev), ErrorKind::Structure);
    }

    #[test]
    fn unknown_fields_at_every_level() {
        let r = |extra: &str| {
            format!(
                r#"{{"version":1,"base_revision":"r","tests":["A"],"original":[{{"test_id":"A","outcome":"pass"{}}}],"variants":[]}}"#,
                extra
            )
        };
        assert_eq!(kind(&r(r#","x":1"#)), ErrorKind::UnknownField);
        assert_eq!(
            kind(
                r#"{"version":1,"base_revision":"r","tests":["A"],"original":[],"variants":[],"extra":1}"#
            ),
            ErrorKind::UnknownField
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                "[]",
                r#"[{"id":"v","results":[],"witnes":null}]"#
            )),
            ErrorKind::UnknownField
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                "[]",
                r#"[{"id":"v","results":[],"witness":{"id":"w","original":"pass","variant":"fail","z":0}}]"#
            )),
            ErrorKind::UnknownField
        );
    }

    #[test]
    fn duplicate_fields_at_every_level() {
        let root = r#"{"version":1,"base_revision":"r","base_revision":"s","tests":["A"],"original":[],"variants":[]}"#;
        assert_eq!(kind(root), ErrorKind::DuplicateField);
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                r#"[{"test_id":"A","outcome":"pass","outcome":"fail"}]"#,
                "[]"
            )),
            ErrorKind::DuplicateField
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                "[]",
                r#"[{"id":"v","results":[],"witness":null,"witness":null}]"#
            )),
            ErrorKind::DuplicateField
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                "[]",
                r#"[{"id":"v","results":[],"witness":{"id":"w","id":"x","original":"pass","variant":"fail"}}]"#
            )),
            ErrorKind::DuplicateField
        );
    }

    #[test]
    fn outcome_must_be_pass_or_fail() {
        for o in ["skip", "PASS", "timeout"] {
            let s = doc(
                r#"["A"]"#,
                &format!(r#"[{{"test_id":"A","outcome":"{o}"}}]"#),
                "[]",
            );
            assert_eq!(kind(&s), ErrorKind::InvalidOutcome, "{o}");
        }
        let s = doc(r#"["A"]"#, r#"[{"test_id":"A","outcome":1}]"#, "[]");
        assert_eq!(kind(&s), ErrorKind::Structure);
        let w = doc(
            r#"["A"]"#,
            "[]",
            r#"[{"id":"v","results":[],"witness":{"id":"w","original":"pass","variant":"error"}}]"#,
        );
        assert_eq!(kind(&w), ErrorKind::InvalidOutcome);
    }

    #[test]
    fn empty_identifiers_and_tests_are_rejected() {
        assert_eq!(
            kind(r#"{"version":1,"base_revision":"","tests":["A"],"original":[],"variants":[]}"#),
            ErrorKind::EmptyIdentifier
        );
        assert_eq!(
            kind(&doc(r#"[""]"#, "[]", "[]")),
            ErrorKind::EmptyIdentifier
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                r#"[{"test_id":"","outcome":"pass"}]"#,
                "[]"
            )),
            ErrorKind::EmptyIdentifier
        );
        assert_eq!(
            kind(&doc(r#"["A"]"#, "[]", r#"[{"id":"","results":[]}]"#)),
            ErrorKind::EmptyIdentifier
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                "[]",
                r#"[{"id":"v","results":[],"witness":{"id":"","original":"pass","variant":"fail"}}]"#
            )),
            ErrorKind::EmptyIdentifier
        );
        assert_eq!(kind(&doc("[]", "[]", "[]")), ErrorKind::EmptyTests);
    }

    #[test]
    fn duplicate_ids_are_rejected_as_exact_strings() {
        assert_eq!(
            kind(&doc(r#"["A","A"]"#, "[]", "[]")),
            ErrorKind::DuplicateTest
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                "[]",
                r#"[{"id":"v","results":[]},{"id":"v","results":[]}]"#
            )),
            ErrorKind::DuplicateVariant
        );
        // Інший регістр і пробіли — різні ідентифікатори.
        validate(
            doc(
                r#"["A","a","A "]"#,
                "[]",
                r#"[{"id":"v","results":[]},{"id":"V","results":[]}]"#,
            )
            .as_bytes(),
        )
        .expect("точні рядки");
    }

    #[test]
    fn undeclared_test_is_rejected_on_either_side() {
        let e = err(&doc(
            r#"["A"]"#,
            r#"[{"test_id":"Z","outcome":"pass"}]"#,
            "[]",
        ));
        assert_eq!(
            (e.kind, e.side),
            (ErrorKind::UndeclaredTest, Some(Side::Original))
        );
        let e = err(&doc(
            r#"["A"]"#,
            "[]",
            r#"[{"id":"v","results":[{"test_id":"Z","outcome":"fail"}]}]"#,
        ));
        assert_eq!(e.side, Some(Side::Variant("v".into())));
        assert_eq!(e.test_id.as_deref(), Some("Z"));
    }

    #[test]
    fn incompleteness_is_valid_data() {
        let s = doc(
            r#"["A","B"]"#,
            r#"[{"test_id":"A","outcome":"fail"}]"#,
            r#"[{"id":"v","results":[]},{"id":"u","results":[{"test_id":"A","outcome":"pass"}],"witness":null}]"#,
        );
        let a = validate(s.as_bytes()).expect("валідний");
        assert!(a.variants.iter().all(|v| v.witness.is_none()));
    }

    #[test]
    fn error_in_one_variant_rejects_everything() {
        let s = doc(
            r#"["A"]"#,
            "[]",
            r#"[{"id":"ok","results":[]},{"id":"bad","results":[{"test_id":"Q","outcome":"pass"}]}]"#,
        );
        assert_eq!(kind(&s), ErrorKind::UndeclaredTest);
    }
}
