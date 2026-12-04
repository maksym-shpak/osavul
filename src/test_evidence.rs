//! Докази про тести: розбір і сувора валідація артефакту виміру v1 у пам'яті. Збір даних і запуск
//! досліджуваного коду поза модулем; невалідний документ відхиляється цілком.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Pass,
    Fail,
}

impl<'de> Deserialize<'de> for Outcome {
    /// Лише точні рядки: похідний enum прийняв би й об'єкт `{"fail":null}`.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Outcome;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("рядок pass або fail")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Outcome, E> {
                match v {
                    "pass" => Ok(Outcome::Pass),
                    "fail" => Ok(Outcome::Fail),
                    _ => Err(E::unknown_variant(v, &["pass", "fail"])),
                }
            }
        }
        d.deserialize_str(V)
    }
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
    require_objects(bytes)?;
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

/// Похідний `Deserialize` приймає позиційні масиви замість об'єктів; v1 дозволяє лише об'єкти.
/// Викликається після успішного типізованого розбору, тож повтори полів уже відхилено.
fn require_objects(bytes: &[u8]) -> Result<(), Error> {
    use serde_json::Value;
    let not_object = |loc: String| {
        Error::at(
            ErrorKind::Structure,
            loc,
            "очікується об'єкт, а не позиційний масив",
        )
    };
    let root: Value = serde_json::from_slice(bytes).map_err(|e| from_serde(&e, bytes))?;
    if !root.is_object() {
        return Err(not_object("$".into()));
    }
    let items = |v: &Value, key: &str| v.get(key).and_then(Value::as_array).cloned();
    let check_list = |list: Option<Vec<Value>>, loc: &str| -> Result<(), Error> {
        for (i, o) in list.unwrap_or_default().iter().enumerate() {
            if !o.is_object() {
                return Err(not_object(format!("{loc}[{i}]")));
            }
        }
        Ok(())
    };
    check_list(items(&root, "original"), "original")?;
    for (i, v) in items(&root, "variants")
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        if !v.is_object() {
            return Err(not_object(format!("variants[{i}]")));
        }
        check_list(items(v, "results"), &format!("variants[{i}].results"))?;
        if let Some(w) = v.get("witness")
            && !w.is_null()
            && !w.is_object()
        {
            return Err(not_object(format!("variants[{i}].witness")));
        }
    }
    Ok(())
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

#[derive(Serialize)]
struct Output {
    version: u8,
    facts: Vec<Fact>,
}

#[derive(Serialize)]
struct Fact {
    scope: Scope,
    criteria: Criteria,
    detected_by: Vec<String>,
    undetermined: Vec<String>,
    detections: Option<usize>,
    sole: &'static str,
    non_equivalence: &'static str,
    basis: Vec<&'static str>,
    gap: &'static str,
    not_measured: Vec<&'static str>,
    validation: Validation,
}

#[derive(Serialize)]
struct Scope {
    base_revision: String,
    variant: String,
    tests: Vec<String>,
}

#[derive(Serialize)]
struct Criteria {
    detection: &'static str,
    sole: &'static str,
    non_equivalence: &'static str,
    gap: &'static str,
}

const CRITERIA: Criteria = Criteria {
    detection: "pass_on_original_and_fail_on_variant",
    sole: "one_detector_and_all_tests_comparable",
    non_equivalence: "suite_detector_or_witness_pass_to_fail",
    gap: "all_tests_pass_on_both_and_witness_pass_to_fail",
};

#[derive(Serialize)]
struct Validation {
    version: u8,
    status: &'static str,
    present: Vec<Reference>,
    missing: Vec<Reference>,
    incomparable: Vec<Reference>,
}

/// Адреса спостереження. Відсутній свідок не має ідентифікатора й адресується полем варіанта.
#[derive(Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Reference {
    role: &'static str,
    id: Option<String>,
    side: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<Outcome>,
}

fn reference(
    role: &'static str,
    id: &str,
    side: &'static str,
    outcome: Option<Outcome>,
) -> Reference {
    Reference {
        role,
        id: Some(id.to_string()),
        side,
        field: None,
        outcome,
    }
}

/// Перевіряє артефакт і повертає компактний JSON фактів з одним завершальним LF.
pub fn compute(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(render(&validate(bytes)?))
}

pub fn render(artifact: &Artifact) -> Vec<u8> {
    let mut tests = artifact.tests.clone();
    tests.sort();
    let original: HashMap<&str, Outcome> = artifact
        .original
        .iter()
        .map(|o| (o.test_id.as_str(), o.outcome))
        .collect();
    let mut variants: Vec<&Variant> = artifact.variants.iter().collect();
    variants.sort_by(|a, b| a.id.cmp(&b.id));
    let facts = variants
        .into_iter()
        .map(|v| fact(artifact, &tests, &original, v))
        .collect();
    let mut out = serde_json::to_vec(&Output { version: 1, facts })
        .expect("серіалізація фактів не може завершитись помилкою");
    out.push(b'\n');
    out
}

fn fact(
    artifact: &Artifact,
    tests: &[String],
    original: &HashMap<&str, Outcome>,
    v: &Variant,
) -> Fact {
    let on_variant: HashMap<&str, Outcome> = v
        .results
        .iter()
        .map(|o| (o.test_id.as_str(), o.outcome))
        .collect();
    let mut detected_by = Vec::new();
    let mut undetermined = Vec::new();
    let mut all_pass = true;
    let (mut present, mut missing, mut incomparable) = (Vec::new(), Vec::new(), Vec::new());
    for t in tests {
        let o = original.get(t.as_str()).copied();
        let r = on_variant.get(t.as_str()).copied();
        let refs = [
            reference("test", t, "original", o),
            reference("test", t, "variant", r),
        ];
        for rf in &refs {
            if rf.outcome.is_some() {
                present.push(rf.clone());
            } else {
                missing.push(rf.clone());
            }
        }
        match (o, r) {
            (Some(Outcome::Pass), Some(Outcome::Fail)) => detected_by.push(t.clone()),
            (Some(Outcome::Pass), Some(Outcome::Pass)) => {}
            _ => {
                undetermined.push(t.clone());
                if o != Some(Outcome::Pass) {
                    incomparable.push(refs[0].clone());
                }
                if r.is_none() {
                    incomparable.push(refs[1].clone());
                }
            }
        }
        all_pass &= o == Some(Outcome::Pass) && r == Some(Outcome::Pass);
    }
    let witness_confirms = match &v.witness {
        Some(w) => {
            present.push(reference("witness", &w.id, "original", Some(w.original)));
            present.push(reference("witness", &w.id, "variant", Some(w.variant)));
            w.original == Outcome::Pass && w.variant == Outcome::Fail
        }
        None => {
            missing.push(Reference {
                role: "witness",
                id: None,
                side: "variant_field",
                field: Some(format!("variants[{}].witness", v.id)),
                outcome: None,
            });
            false
        }
    };
    for list in [&mut present, &mut missing, &mut incomparable] {
        list.sort();
    }
    let known = detected_by.len();
    let exact = undetermined.is_empty();
    let sole = match (exact, known) {
        (true, 1) => "yes",
        (true, _) => "no",
        (false, n) if n >= 2 => "no",
        _ => "unknown",
    };
    let mut basis = Vec::new();
    if known > 0 {
        basis.push("suite");
    }
    if witness_confirms {
        basis.push("witness");
    }
    let gap = if known > 0 {
        "no"
    } else if all_pass && witness_confirms {
        "confirmed"
    } else {
        "unknown"
    };
    let mut not_measured = Vec::new();
    if artifact.original.is_empty() {
        not_measured.push("original_results");
    }
    if v.results.is_empty() {
        not_measured.push("variant_results");
    }
    if v.witness.is_none() {
        not_measured.push("witness");
    }
    Fact {
        scope: Scope {
            base_revision: artifact.base_revision.clone(),
            variant: v.id.clone(),
            tests: tests.to_vec(),
        },
        criteria: CRITERIA,
        detections: exact.then_some(known),
        detected_by,
        undetermined,
        sole,
        non_equivalence: if basis.is_empty() {
            "unknown"
        } else {
            "confirmed"
        },
        basis,
        gap,
        not_measured,
        validation: Validation {
            version: 1,
            status: "valid",
            present,
            missing,
            incomparable,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPLETE: &[u8] = include_bytes!("../tests/fixtures/test-evidence/complete.json");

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
        assert_eq!(
            kind(r#"{"version":2,"x":1}"#),
            ErrorKind::UnsupportedVersion
        );
    }

    #[test]
    fn missing_and_mistyped_fields_are_structure_errors() {
        assert_eq!(kind(r#"{"version":1}"#), ErrorKind::Structure);
        assert_eq!(kind("[]"), ErrorKind::Structure);
        let full = |root: &str| root.to_string();
        assert_eq!(
            kind(&full(r#"[1,"r",["A"],[],[{"id":"v","results":[]}]]"#)),
            ErrorKind::Structure
        );
        assert_eq!(
            kind(&doc(r#"["A"]"#, "[]", r#"[["v",[]]]"#)),
            ErrorKind::Structure
        );
        assert_eq!(
            kind(&doc(r#"["A"]"#, r#"[["A","pass"]]"#, "[]")),
            ErrorKind::Structure
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                "[]",
                r#"[{"id":"v","results":[["A","pass"]]}]"#
            )),
            ErrorKind::Structure
        );
        assert_eq!(
            kind(&doc(
                r#"["A"]"#,
                "[]",
                r#"[{"id":"v","results":[],"witness":["w","pass","fail"]}]"#
            )),
            ErrorKind::Structure
        );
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
        let s = doc(
            r#"["A"]"#,
            r#"[{"test_id":"A","outcome":{"fail":null}}]"#,
            "[]",
        );
        assert_eq!(kind(&s), ErrorKind::Structure);
        assert!(compute(s.as_bytes()).is_err());
        let w = doc(
            r#"["A"]"#,
            "[]",
            r#"[{"id":"v","results":[],"witness":{"id":"w","original":"pass","variant":{"fail":null}}}]"#,
        );
        assert_eq!(kind(&w), ErrorKind::Structure);
        assert!(compute(w.as_bytes()).is_err());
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
        assert_eq!(a.original.len(), 1);
        assert_eq!(
            (a.original[0].test_id.as_str(), a.original[0].outcome),
            ("A", Outcome::Fail)
        );
        let ids: Vec<&str> = a.variants.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["v", "u"]);
        // Варіант без результатів прийнято з порожнім списком, а не відкинуто чи доповнено.
        assert!(a.variants[0].results.is_empty());
        assert_eq!(a.variants[1].results.len(), 1);
        assert_eq!(
            (
                a.variants[1].results[0].test_id.as_str(),
                a.variants[1].results[0].outcome
            ),
            ("A", Outcome::Pass)
        );
        assert!(a.variants[0].witness.is_none());
        assert!(a.variants[1].witness.is_none());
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

    fn facts_of(input: &str) -> serde_json::Value {
        serde_json::from_slice(&compute(input.as_bytes()).expect("валідний")).unwrap()
    }

    fn fixture(name: &str) -> Vec<u8> {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/test-evidence");
        std::fs::read(dir.join(name)).unwrap()
    }

    #[test]
    fn corpus_matches_expected_tsv() {
        let table = String::from_utf8(fixture("expected.tsv")).unwrap();
        let mut rows = 0;
        for row in table.lines().skip(1) {
            let f: Vec<&str> = row.split('\t').collect();
            assert_eq!(f.len(), 6, "{row}");
            let input = fixture(f[0]);
            match (f[1], f[2]) {
                (golden, "-") => {
                    let got = compute(&input).unwrap_or_else(|e| panic!("{}: {e}", f[0]));
                    let want: serde_json::Value = serde_json::from_slice(&fixture(golden)).unwrap();
                    let got_value: serde_json::Value = serde_json::from_slice(&got).unwrap();
                    assert_eq!(got_value, want, "{}", f[0]);
                }
                ("-", "duplicate_observation") => {
                    let e = compute(&input).expect_err(f[0]);
                    assert_eq!(e.kind, ErrorKind::DuplicateObservation, "{}", f[0]);
                    assert_eq!(e.test_id.as_deref(), Some(f[3]), "{}", f[0]);
                    let side = match f[4] {
                        "original" => Side::Original,
                        _ => Side::Variant(f[5].into()),
                    };
                    assert_eq!(e.side, Some(side), "{}", f[0]);
                }
                other => panic!("{}: невідоме очікування {other:?}", f[0]),
            }
            rows += 1;
        }
        assert_eq!(rows, 4);
    }

    #[test]
    fn output_is_compact_lf_terminated_and_repeatable() {
        let a = compute(COMPLETE).unwrap();
        assert_eq!(a, compute(COMPLETE).unwrap());
        let text = std::str::from_utf8(&a).unwrap();
        assert!(text.ends_with("}\n"));
        assert_eq!(text.matches('\n').count(), 1);
        assert!(text.starts_with(
            r#"{"version":1,"facts":[{"scope":{"base_revision":"rev-1","variant":"v1""#
        ));
    }

    #[test]
    fn input_order_does_not_change_bytes() {
        let mut v: serde_json::Value = serde_json::from_slice(COMPLETE).unwrap();
        for key in ["tests", "original", "variants"] {
            v[key].as_array_mut().unwrap().reverse();
        }
        for variant in v["variants"].as_array_mut().unwrap() {
            variant["results"].as_array_mut().unwrap().reverse();
        }
        assert_eq!(
            compute(&serde_json::to_vec(&v).unwrap()).unwrap(),
            compute(COMPLETE).unwrap()
        );
    }

    #[test]
    fn two_known_detectors_exclude_sole_despite_undetermined_test() {
        let f = facts_of(&doc(
            r#"["A","B","C"]"#,
            r#"[{"test_id":"A","outcome":"pass"},{"test_id":"B","outcome":"pass"},{"test_id":"C","outcome":"pass"}]"#,
            r#"[{"id":"v","results":[{"test_id":"A","outcome":"fail"},{"test_id":"B","outcome":"fail"}],"witness":{"id":"w","original":"pass","variant":"fail"}}]"#,
        ));
        let f = &f["facts"][0];
        assert_eq!(f["detected_by"], serde_json::json!(["A", "B"]));
        assert_eq!(f["undetermined"], serde_json::json!(["C"]));
        assert_eq!(f["detections"], serde_json::Value::Null);
        assert_eq!(f["sole"], "no");
        assert_eq!(f["basis"], serde_json::json!(["suite", "witness"]));
        assert_eq!(f["gap"], "no");
    }

    #[test]
    fn failing_original_is_incomparable_with_reference_to_existing_result() {
        let f = facts_of(&doc(
            r#"["A"]"#,
            r#"[{"test_id":"A","outcome":"fail"}]"#,
            r#"[{"id":"v","results":[{"test_id":"A","outcome":"fail"}],"witness":{"id":"w","original":"pass","variant":"fail"}}]"#,
        ));
        let f = &f["facts"][0];
        assert_eq!(f["detected_by"], serde_json::json!([]));
        assert_eq!(f["undetermined"], serde_json::json!(["A"]));
        assert_eq!(f["detections"], serde_json::Value::Null);
        assert_eq!(f["sole"], "unknown");
        assert_eq!(f["gap"], "unknown");
        assert_eq!(f["basis"], serde_json::json!(["witness"]));
        assert_eq!(
            f["validation"]["incomparable"],
            serde_json::json!([{"role":"test","id":"A","side":"original","outcome":"fail"}])
        );
    }

    #[test]
    fn wholly_absent_groups_are_listed_in_not_measured() {
        let f = facts_of(&doc(r#"["A"]"#, "[]", r#"[{"id":"v","results":[]}]"#));
        let f = &f["facts"][0];
        assert_eq!(
            f["not_measured"],
            serde_json::json!(["original_results", "variant_results", "witness"])
        );
        assert_eq!(f["sole"], "unknown");
        assert_eq!(f["non_equivalence"], "unknown");
        assert_eq!(f["basis"], serde_json::json!([]));
    }
}
