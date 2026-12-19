//! Пофайловий JSON-звіт `.ts`, `.tsx` і `.rs` за однією з методик `Metric` (цикломатична, когнітивна складність чи
//! `loc`) для коміту або диска. Самі підрахунки виконують модулі методик.

use serde::Serialize;

use crate::git_tree::{self, ReadError};
use crate::local_tree::{self, InputKind};
use crate::rust_cognitive;
use crate::rust_cyclomatic;
use crate::rust_loc;
use crate::rust_source;
use crate::source_kind::{self, Lang, Measure};
use crate::ts_cognitive;
use crate::ts_cyclomatic;
use crate::ts_loc;

/// Шлях і результат читання його вмісту.
pub struct FileInput {
    pub path: Vec<u8>,
    pub content: Result<Vec<u8>, ReadError>,
}

pub struct Report {
    /// Один компактний JSON із завершальним LF.
    pub json: Vec<u8>,
    pub complete: bool,
}

/// Обрана метрика: визначає політику відбору, `methodologies`, `scope.suffixes` і ключ бала.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Cyclomatic,
    Cognitive,
    Loc,
}

impl Metric {
    /// Методики звіту в порядку виводу; мову запису визначає суфікс шляху.
    fn methodologies(self) -> Vec<Methodology> {
        match self {
            Metric::Cyclomatic => vec![
                Methodology::new("ts-cyclomatic", 2),
                Methodology::new("js-cyclomatic", 1),
                Methodology::new("rust-cyclomatic", 1),
            ],
            Metric::Cognitive => vec![
                Methodology::new("ts-cognitive", 2),
                Methodology::new("js-cognitive", 1),
                Methodology::new("rust-cognitive", 1),
            ],
            Metric::Loc => vec![
                Methodology::new("ts-loc", 2),
                Methodology::new("js-loc", 1),
                Methodology::new("rust-loc", 1),
            ],
        }
    }

    fn policy(self) -> &'static local_tree::Policy {
        &local_tree::COMPLEXITY
    }

    fn measure(self) -> Measure {
        match self {
            Metric::Cyclomatic => Measure::Cyclomatic,
            Metric::Cognitive => Measure::Cognitive,
            Metric::Loc => Measure::Loc,
        }
    }

    fn suffixes(self) -> &'static [&'static str] {
        source_kind::suffixes(self.measure())
    }

    /// Явна диспетчеризація за режимом реєстру; ключ без підтримки не потрапляє до TypeScript.
    pub(crate) fn score(
        self,
        path: &[u8],
        content: &[u8],
    ) -> Result<u64, crate::ts_source::ScoreError> {
        use crate::ts_source::ScoreError;
        let Some(parser) = source_kind::parser_of(path).filter(|_| self.supports(path)) else {
            return Err(ScoreError::Unsupported);
        };
        match (self, parser.lang()) {
            (Metric::Cyclomatic, Lang::Rust) => rust_cyclomatic::score(content),
            (Metric::Cyclomatic, Lang::TypeScript | Lang::JavaScript) => {
                ts_cyclomatic::score(path, content)
            }
            (Metric::Cognitive, Lang::Rust) => rust_cognitive::score(content),
            (Metric::Cognitive, Lang::TypeScript | Lang::JavaScript) => {
                ts_cognitive::score(path, content)
            }
            (Metric::Loc, Lang::Rust) => rust_loc::score(content),
            (Metric::Loc, Lang::TypeScript | Lang::JavaScript) => ts_loc::score(path, content),
        }
    }

    pub(crate) fn supports(self, path: &[u8]) -> bool {
        source_kind::supports(self.measure(), path)
    }

    fn value(self, score: Option<u64>) -> ScoreField {
        match self {
            Metric::Cyclomatic => ScoreField::Cyclomatic { cyclomatic: score },
            Metric::Cognitive => ScoreField::Cognitive { cognitive: score },
            Metric::Loc => ScoreField::Loc { loc: score },
        }
    }
}

/// Рівно один ключ бала на місці поля запису; `null` зберігається явно.
#[derive(Serialize)]
#[serde(untagged)]
enum ScoreField {
    Cyclomatic { cyclomatic: Option<u64> },
    Cognitive { cognitive: Option<u64> },
    Loc { loc: Option<u64> },
}

/// Елемент масиву `methodologies`, спільний для звітів складності, дублювання й покриття.
#[derive(Serialize)]
pub struct Methodology {
    id: &'static str,
    version: u32,
}

impl Methodology {
    pub fn new(id: &'static str, version: u32) -> Self {
        Methodology { id, version }
    }
}

/// Область звіту: вид входу й суфікси, які визначає команда та метрика.
#[derive(Serialize)]
pub struct Scope {
    input: &'static str,
    entries: &'static str,
    suffixes: &'static [&'static str],
    skipped: SkippedJson,
}

/// Обов'язкове `scope.skipped`: порядок полів і байтовий порядок суфіксів задають серіалізацію.
#[derive(Serialize)]
struct SkippedJson {
    unsupported: local_tree::Skipped,
    generated: local_tree::Skipped,
}

impl Scope {
    pub fn new(
        input: &'static str,
        suffixes: &'static [&'static str],
        skips: local_tree::Skips,
    ) -> Self {
        Scope {
            input,
            entries: "regular-files",
            suffixes,
            skipped: SkippedJson {
                unsupported: skips.unsupported,
                generated: skips.generated,
            },
        }
    }
}

#[derive(Serialize)]
struct FileRecord {
    path: Option<String>,
    #[serde(rename = "pathBytes", skip_serializing_if = "Option::is_none")]
    path_bytes: Option<String>,
    #[serde(flatten)]
    score: ScoreField,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'static str>,
}

#[derive(Serialize)]
struct Document<'a> {
    sha: Option<&'a str>,
    source: &'static str,
    methodologies: Vec<Methodology>,
    scope: Scope,
    complete: bool,
    files: Vec<FileRecord>,
    total: Option<u64>,
}

/// Походження даних звіту; воно однозначно задає `sha` і `scope.input`.
pub enum Origin<'a> {
    Commit(&'a str),
    File,
    Directory,
}

impl Origin<'_> {
    /// Значення полів `sha` і `scope.input`.
    pub fn fields(&self) -> (Option<&str>, &'static str) {
        match *self {
            Origin::Commit(sha) => (Some(sha), "git-tree"),
            Origin::File => (None, "file"),
            Origin::Directory => (None, "directory"),
        }
    }
}

/// Пара полів `path` / `pathBytes`: рядок для UTF-8, інакше `null` і hex усіх байтів.
pub fn path_fields(path: &[u8]) -> (Option<String>, Option<String>) {
    match std::str::from_utf8(path) {
        Ok(text) => (Some(text.to_string()), None),
        Err(_) => (None, Some(hex(path))),
    }
}

/// Розв'язує ревізію й повертає власний SHA та файли в порядку інвентарю.
pub fn git_inputs(
    rev: &str,
    policy: &local_tree::Policy,
) -> Result<(String, Vec<FileInput>, local_tree::Skips), String> {
    git_inputs_excluding(rev, policy, &|_| false)
}

/// Як `git_inputs`; ключі з `not_counted` не додаються до пропусків.
pub fn git_inputs_excluding(
    rev: &str,
    policy: &local_tree::Policy,
    not_counted: &dyn Fn(&[u8]) -> bool,
) -> Result<(String, Vec<FileInput>, local_tree::Skips), String> {
    let inventory = git_tree::inventory_excluding(rev, policy, not_counted)?;
    let mut skips = inventory.skips;
    let contents = git_tree::read_contents(&inventory.entries);
    let files = inventory
        .entries
        .into_iter()
        .zip(contents)
        .map(|(entry, content)| FileInput {
            path: entry.path,
            content,
        })
        .collect();
    let files = local_tree::exclude_generated(files, &mut skips, not_counted);
    Ok((inventory.sha, files, skips))
}

pub fn local_inputs(
    path: &std::path::Path,
    policy: &local_tree::Policy,
) -> Result<(InputKind, Vec<FileInput>, local_tree::Skips), String> {
    local_tree::collect(path, policy)
}

/// Як `local_inputs`; ключі з `not_counted` не додаються до пропусків.
pub fn local_inputs_excluding(
    path: &std::path::Path,
    policy: &local_tree::Policy,
    not_counted: &dyn Fn(&[u8]) -> bool,
) -> Result<(InputKind, Vec<FileInput>, local_tree::Skips), String> {
    local_tree::collect_excluding(path, policy, not_counted)
}

impl From<InputKind> for Origin<'static> {
    fn from(kind: InputKind) -> Self {
        match kind {
            InputKind::File => Origin::File,
            InputKind::Directory => Origin::Directory,
        }
    }
}

/// Будує звіт із готових даних. Порядок `files` збігається з порядком входу.
///
/// Помилка читання чи підрахунку одного файла не скасовує інших: його запис дістає `null` замість
/// бала та причину в `error`, `total` стає `null`, а `complete` — `false`. Порожній вхід дає повний
/// звіт із `total` 0.
pub fn build(
    origin: Origin<'_>,
    metric: Metric,
    files: Vec<FileInput>,
    skips: local_tree::Skips,
) -> Report {
    let (sha, input) = origin.fields();
    let mut records = Vec::with_capacity(files.len());
    let mut total = Some(0u64);
    for file in files {
        let (path, path_bytes) = path_fields(&file.path);
        let outcome = match &file.content {
            Ok(content) => metric.score(&file.path, content).map_err(|e| e.reason()),
            Err(e) => Err(e.reason()),
        };
        match outcome {
            Ok(score) => {
                total = total.map(|t| t + score);
                records.push(FileRecord {
                    path,
                    path_bytes,
                    score: metric.value(Some(score)),
                    error: None,
                });
            }
            Err(reason) => {
                total = None;
                records.push(FileRecord {
                    path,
                    path_bytes,
                    score: metric.value(None),
                    error: Some(reason),
                });
            }
        }
    }
    let complete = total.is_some();
    let doc = Document {
        sha,
        source: "osavul",
        methodologies: metric.methodologies(),
        scope: Scope::new(input, metric.suffixes(), skips),
        complete,
        files: records,
        total,
    };
    let mut json =
        serde_json::to_vec(&doc).expect("серіалізація звіту не може завершитись помилкою");
    json.push(b'\n');
    Report { json, complete }
}

/// Вимірює коміт `rev` у поточному Git-репозиторії. `Err` — фатальна відмова до отримання звіту.
pub fn measure(rev: &str, metric: Metric) -> Result<Report, String> {
    let (sha, files, skips) = git_inputs(rev, metric.policy())?;
    build_guarded(Origin::Commit(&sha), metric, files, skips)
}

/// Вимірює поточний вміст локального файла або теки. `Err` — фатальна відмова обходу.
pub fn measure_local(path: &std::path::Path, metric: Metric) -> Result<Report, String> {
    let (kind, files, skips) = local_inputs(path, metric.policy())?;
    build_guarded(kind.into(), metric, files, skips)
}

/// Звіт із файлами Rust збирається послідовно на потоці з великим стеком: допуск файла розрахований
/// на нього, а не на стек головного потоку. Без `.rs` потік не потрібен. `Err` — потік не створено.
fn build_guarded(
    origin: Origin<'_>,
    metric: Metric,
    files: Vec<FileInput>,
    skips: local_tree::Skips,
) -> Result<Report, String> {
    if files
        .iter()
        .any(|f| source_kind::language_of(&f.path) == Some(Lang::Rust))
    {
        rust_source::on_worker(|| build(origin, metric, files, skips))
    } else {
        Ok(build(origin, metric, files, skips))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::file;

    const CY: Metric = Metric::Cyclomatic;
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn plain(origin: Origin<'_>, metric: Metric, files: Vec<FileInput>) -> Report {
        build(origin, metric, files, local_tree::Skips::default())
    }

    fn json(report: &Report) -> serde_json::Value {
        serde_json::from_slice(&report.json).unwrap()
    }

    #[test]
    fn empty_inventory_is_complete_with_zero_total() {
        let report = plain(Origin::Commit(SHA), CY, vec![]);
        assert!(report.complete);
        assert_eq!(
            String::from_utf8(report.json).unwrap(),
            format!(
                "{{\"sha\":\"{SHA}\",\"source\":\"osavul\",\"methodologies\":[{{\"id\":\"ts-cyclomatic\",\"version\":2}},{{\"id\":\"js-cyclomatic\",\"version\":1}},{{\"id\":\"rust-cyclomatic\",\"version\":1}}],\"scope\":{{\"input\":\"git-tree\",\"entries\":\"regular-files\",\"suffixes\":[\".ts\",\".tsx\",\".mts\",\".cts\",\".js\",\".jsx\",\".mjs\",\".cjs\",\".rs\"],\"skipped\":{{\"unsupported\":{{}},\"generated\":{{}}}}}},\"complete\":true,\"files\":[],\"total\":0}}\n"
            )
        );
    }

    #[test]
    fn complete_report_keeps_zeros_and_sums_all() {
        let report = plain(
            Origin::Commit(SHA),
            CY,
            vec![
                file(b"a.ts", b"const x = 1;"),
                file(b"b.ts", b"function f() { if (a) {} }"),
                file(b"c.rs", b"fn f(a: bool) { if a && a {} }"),
            ],
        );
        let v = json(&report);
        assert!(report.complete);
        assert_eq!(v["files"][0]["cyclomatic"], 0);
        assert_eq!(v["files"][1]["cyclomatic"], 2);
        assert_eq!(v["files"][2]["cyclomatic"], 3);
        assert_eq!(v["total"], 5);
    }

    #[test]
    fn failed_rust_file_keeps_other_scores_and_nulls_total() {
        let report = plain(
            Origin::Commit(SHA),
            CY,
            vec![file(b"a.rs", b"fn async() {}"), file(b"b.rs", b"fn f() {}")],
        );
        let v = json(&report);
        assert!(!report.complete);
        assert_eq!(v["files"][0]["cyclomatic"], serde_json::Value::Null);
        assert_eq!(v["files"][0]["error"], "syntax-error");
        assert_eq!(v["files"][1]["cyclomatic"], 1);
        assert_eq!(v["total"], serde_json::Value::Null);
    }

    // Виявляє втрату запису файла з помилкою читання або повну чи нульову суму неповного звіту.
    #[test]
    fn read_error_keeps_path_and_makes_report_incomplete() {
        let report = plain(
            Origin::Commit(SHA),
            CY,
            vec![
                file(b"a.ts", b"function f() {}"),
                FileInput {
                    path: b"b.ts".to_vec(),
                    content: Err(ReadError),
                },
            ],
        );
        let v = json(&report);
        assert!(!report.complete);
        assert_eq!(v["complete"], false);
        assert_eq!(v["total"], serde_json::Value::Null);
        assert_eq!(v["files"][0]["cyclomatic"], 1);
        assert_eq!(v["files"][1]["path"], "b.ts");
        assert_eq!(v["files"][1]["cyclomatic"], serde_json::Value::Null);
        assert_eq!(v["files"][1]["error"], "read-error");
    }

    // Виявляє пошкодження шляху при екрануванні та розрив одного рядка JSON переносом у шляху.
    #[test]
    fn utf8_path_is_escaped_and_roundtrips() {
        let path = "q\"\\\n\u{1}є.ts";
        let report = plain(Origin::Commit(SHA), CY, vec![file(path.as_bytes(), b"")]);
        let text = String::from_utf8(report.json.clone()).unwrap();
        assert!(!text[..text.len() - 1].contains('\n'));
        assert_eq!(json(&report)["files"][0]["path"], path);
        assert!(json(&report)["files"][0].get("pathBytes").is_none());
    }

    // Виявляє втрату байтів шляху не в UTF-8: `path` лишається `null`, а байти йдуть у `pathBytes`.
    #[test]
    fn non_utf8_path_uses_path_bytes_after_null_path() {
        let report = plain(
            Origin::Commit(SHA),
            CY,
            vec![file(b"\xff/\xfe.ts", b"function f() {}")],
        );
        let text = String::from_utf8(report.json.clone()).unwrap();
        assert!(text.contains(
            "\"files\":[{\"path\":null,\"pathBytes\":\"ff2ffe2e7473\",\"cyclomatic\":1}]"
        ));
        assert!(report.complete);
    }

    #[test]
    fn local_origins_have_explicit_null_sha_and_input_kind() {
        for (origin, input) in [(Origin::File, "file"), (Origin::Directory, "directory")] {
            let report = plain(origin, CY, vec![]);
            let v = json(&report);
            assert!(v.as_object().unwrap().contains_key("sha"));
            assert!(v["sha"].is_null());
            assert_eq!(v["scope"]["input"], input);
            let text = String::from_utf8(report.json).unwrap();
            assert!(text.starts_with("{\"sha\":null,\"source\":\"osavul\""));
        }
    }

    #[test]
    fn cognitive_error_keeps_explicit_null_between_path_bytes_and_error() {
        let report = plain(
            Origin::Commit(SHA),
            Metric::Cognitive,
            vec![FileInput {
                path: b"\xff.ts".to_vec(),
                content: Err(ReadError),
            }],
        );
        let text = String::from_utf8(report.json).unwrap();
        assert!(text.contains("\"methodologies\":[{\"id\":\"ts-cognitive\",\"version\":2},{\"id\":\"js-cognitive\",\"version\":1},{\"id\":\"rust-cognitive\",\"version\":1}]"));
        assert!(text.contains("\"suffixes\":[\".ts\",\".tsx\",\".mts\",\".cts\",\".js\",\".jsx\",\".mjs\",\".cjs\",\".rs\"]"));
        assert!(text.contains(
            "\"files\":[{\"path\":null,\"pathBytes\":\"ff2e7473\",\"cognitive\":null,\"error\":\"read-error\"}]"
        ));
        assert!(!text.contains("cyclomatic\":"));
    }

    #[test]
    fn cognitive_scores_use_cognitive_key_and_sum() {
        let report = plain(
            Origin::Commit(SHA),
            Metric::Cognitive,
            vec![
                file(b"a.ts", b"function f() { if (a) {} }"),
                file(b"b.rs", b"fn f(a: bool) { if a { if a {} } }"),
                file(b"c.rs", b"fn async() {}"),
                file(b"d.rs", b"fn f(a: bool) { if a && a || a {} }"),
            ],
        );
        let v = json(&report);
        assert_eq!(v["files"][0]["cognitive"], 1);
        assert!(v["files"][0].get("cyclomatic").is_none());
        assert_eq!(v["files"][1]["cognitive"], 3);
        assert_eq!(v["files"][2]["cognitive"], serde_json::Value::Null);
        assert_eq!(v["files"][2]["error"], "syntax-error");
        assert_eq!(v["files"][3]["cognitive"], 3);
        assert_eq!(v["complete"], false);
        assert_eq!(v["total"], serde_json::Value::Null);

        let report = plain(
            Origin::Commit(SHA),
            Metric::Cognitive,
            vec![
                file(b"a.ts", b"function f() { if (a) {} }"),
                file(b"b.rs", b"fn f(a: bool) { if a { if a {} } }"),
            ],
        );
        assert_eq!(json(&report)["total"], 4);
    }

    #[test]
    fn loc_error_keeps_explicit_null_between_path_bytes_and_error() {
        let report = plain(
            Origin::Commit(SHA),
            Metric::Loc,
            vec![FileInput {
                path: b"\xff.ts".to_vec(),
                content: Err(ReadError),
            }],
        );
        let text = String::from_utf8(report.json).unwrap();
        assert!(text.contains("\"methodologies\":[{\"id\":\"ts-loc\",\"version\":2},{\"id\":\"js-loc\",\"version\":1},{\"id\":\"rust-loc\",\"version\":1}]"));
        assert!(text.contains(
            "\"files\":[{\"path\":null,\"pathBytes\":\"ff2e7473\",\"loc\":null,\"error\":\"read-error\"}]"
        ));
        assert!(text.contains("\"complete\":false"));
        assert!(text.contains("\"total\":null"));
    }

    #[test]
    fn loc_scores_use_loc_key_and_sum_with_zero() {
        let report = plain(
            Origin::Commit(SHA),
            Metric::Loc,
            vec![file(b"a.ts", b"// c\n"), file(b"b.ts", b"let a;\nlet b;\n")],
        );
        let v = json(&report);
        assert_eq!(v["files"][0]["loc"], 0);
        assert_eq!(v["files"][1]["loc"], 2);
        assert!(v["files"][1].get("cyclomatic").is_none());
        assert_eq!(v["complete"], true);
        assert_eq!(v["total"], 2);
    }

    // Виявляє зміну порядку карт у `scope.skipped` і втрату байтового порядку суфіксів.
    #[test]
    fn skipped_serializes_unsupported_then_generated_in_byte_order() {
        let mut skips = local_tree::Skips::default();
        skips.unsupported.insert(".py", 2);
        skips.unsupported.insert(".go", 1);
        skips.generated.insert(".mts", 1);
        skips.generated.insert(".js", 3);
        let scope = serde_json::to_string(&Scope::new("directory", &[".ts"], skips)).unwrap();
        assert_eq!(
            scope,
            r#"{"input":"directory","entries":"regular-files","suffixes":[".ts"],"skipped":{"unsupported":{".go":1,".py":2},"generated":{".js":3,".mts":1}}}"#
        );
    }
}
