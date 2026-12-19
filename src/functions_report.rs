//! Пофункційний JSON-звіт сімейства JS/TS і `.rs` для коміту, одного файла коміту або диска.
//! Самі записи й бали дають `ts_functions` і `rust_functions`; тут лише відбір входу, пофайлові
//! стани й серіалізація.

use serde::Serialize;

use crate::complexity_report::{
    FileInput, Methodology, Origin, Report, Scope, git_inputs, local_inputs, path_fields,
};
use crate::function_metrics::{Body, Described, Descriptor, FunctionRecord, Pos, Totals};
use crate::generated;
use crate::git_tree;
use crate::local_tree;
use crate::rust_functions;
use crate::rust_source;
use crate::source_kind::{self, Lang, Measure};
use crate::ts_functions;

#[derive(Serialize)]
pub(crate) struct FunctionJson<'a> {
    name: Option<&'a str>,
    #[serde(rename = "nameAt")]
    name_at: Pos,
    start: Pos,
    body: Body,
    cyclomatic: u64,
    cognitive: u64,
    nesting: u32,
    lines: u32,
    params: u32,
}

/// `functions` і `outside` без `skip`: у нерозібраного файла обидва явно `null`.
#[derive(Serialize)]
struct FileRecord<'a> {
    path: Option<String>,
    #[serde(rename = "pathBytes", skip_serializing_if = "Option::is_none")]
    path_bytes: Option<String>,
    functions: Option<Vec<FunctionJson<'a>>>,
    outside: Option<Totals>,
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
    files: Vec<FileRecord<'a>>,
}

/// Мова аналізатора за реєстром; ключ без аналізатора не потрапляє до TypeScript.
fn lang_of(path: &[u8]) -> Option<Lang> {
    source_kind::language_of(path)
}

/// Чи потрібен потік із великим стеком: лише коли серед ключів є Rust.
pub(crate) fn needs_rust_worker<'a>(paths: impl IntoIterator<Item = &'a [u8]>) -> bool {
    paths.into_iter().any(|p| lang_of(p) == Some(Lang::Rust))
}

/// Записи з внутрішніми описами власного тексту: той самий вибір аналізатора за шляхом.
pub(crate) fn analyze_described(
    path: &[u8],
    content: &[u8],
) -> Result<(Vec<Described>, Totals), crate::ts_source::ScoreError> {
    match lang_of(path) {
        Some(Lang::Rust) => rust_functions::analyze_described(content),
        Some(Lang::TypeScript | Lang::JavaScript) => ts_functions::analyze_described(path, content),
        None => Err(crate::ts_source::ScoreError::Unsupported),
    }
}

/// Лише описи історичної версії; складність не обчислюється. Шлях задає режим парсера.
pub(crate) fn describe(
    path: &[u8],
    content: &[u8],
) -> Result<Vec<Descriptor>, crate::ts_source::ScoreError> {
    match lang_of(path) {
        Some(Lang::Rust) => rust_functions::describe(content),
        Some(Lang::TypeScript | Lang::JavaScript) => ts_functions::describe(path, content),
        None => Err(crate::ts_source::ScoreError::Unsupported),
    }
}

/// Записи й `outside` одного файла або стабільна причина відмови.
pub(crate) fn analyze(file: &FileInput) -> Result<(Vec<FunctionRecord>, Totals), &'static str> {
    let content = file.content.as_ref().map_err(|e| e.reason())?;
    let result = match lang_of(&file.path) {
        Some(Lang::Rust) => rust_functions::analyze(content),
        Some(Lang::TypeScript | Lang::JavaScript) => ts_functions::analyze(&file.path, content),
        None => Err(crate::ts_source::ScoreError::Unsupported),
    };
    result.map_err(|e| e.reason())
}

/// Будує звіт із готових даних. Порядок `files` збігається з порядком входу.
///
/// Помилка одного файла не скасовує інших: його запис дістає `null` у `functions` і `outside`,
/// причину в `error`, а `complete` стає `false`. Порожній вхід дає повний звіт.
pub fn build(origin: Origin<'_>, files: Vec<FileInput>, skips: local_tree::Skips) -> Report {
    let (sha, input) = origin.fields();
    let analyzed: Vec<_> = files.iter().map(analyze).collect();
    let complete = analyzed.iter().all(Result::is_ok);
    let records = files
        .iter()
        .zip(&analyzed)
        .map(|(file, outcome)| {
            let (path, path_bytes) = path_fields(&file.path);
            match outcome {
                Ok((functions, outside)) => FileRecord {
                    path,
                    path_bytes,
                    functions: Some(functions.iter().map(function_json).collect()),
                    outside: Some(*outside),
                    error: None,
                },
                Err(reason) => FileRecord {
                    path,
                    path_bytes,
                    functions: None,
                    outside: None,
                    error: Some(reason),
                },
            }
        })
        .collect();
    let doc = Document {
        sha,
        source: "osavul",
        methodologies: vec![
            Methodology::new("ts-functions", 1),
            Methodology::new("js-functions", 1),
            Methodology::new("rust-functions", 1),
        ],
        scope: Scope::new(input, source_kind::suffixes(Measure::Functions), skips),
        complete,
        files: records,
    };
    let mut json =
        serde_json::to_vec(&doc).expect("серіалізація звіту не може завершитись помилкою");
    json.push(b'\n');
    Report { json, complete }
}

pub(crate) fn function_json(record: &FunctionRecord) -> FunctionJson<'_> {
    let d = &record.draft;
    FunctionJson {
        name: d.name.as_deref(),
        name_at: d.name_at,
        start: d.start,
        body: d.body,
        cyclomatic: record.cyclomatic,
        cognitive: record.cognitive,
        nesting: d.nesting,
        lines: d.lines,
        params: d.params,
    }
}

/// Усі файли ревізії. `Err` — фатальна відмова до отримання звіту.
pub fn measure(rev: &str) -> Result<Report, String> {
    let (sha, files, skips) = git_inputs(rev, &local_tree::COMPLEXITY)?;
    build_guarded(Origin::Commit(&sha), files, skips)
}

/// Один файл ревізії за точним байтовим ключем від кореня дерева. Ключ шукається серед усіх
/// звичайних записів до перевірки підтримки; вміст читається лише для знайденого підтримуваного
/// запису, а решта дерева на звіт не впливає.
pub fn measure_file(rev: &str, key: &[u8]) -> Result<Report, String> {
    let (sha, entries) = git_tree::entries_at(rev, key)?;
    let entry = select(entries, key)?;
    // Ознака імені достатня без читання вмісту; решту перевіряємо на прочитаних байтах.
    reject_generated(key, None)?;
    let content = git_tree::read_contents(std::slice::from_ref(&entry))
        .pop()
        .expect("read_contents повертає елемент на кожен запис");
    if let Ok(bytes) = &content {
        reject_generated(key, Some(bytes))?;
    }
    let files = vec![FileInput {
        path: entry.path,
        content,
    }];
    // Решта дерева не входить до вибірки: пропусків немає.
    build_guarded(Origin::Commit(&sha), files, local_tree::Skips::default())
}

/// Поточний вміст локального файла або теки.
pub fn measure_local(path: &std::path::Path) -> Result<Report, String> {
    let (kind, files, skips) = local_inputs(path, &local_tree::COMPLEXITY)?;
    build_guarded(kind.into(), files, skips)
}

/// Точний збіг байтів без нормалізації серед усіх звичайних записів; потім перевірка підтримки з
/// окремою причиною для відсутнього запису, відомого коду без підтримки й файла поза реєстром.
fn select(entries: Vec<git_tree::Entry>, key: &[u8]) -> Result<git_tree::Entry, String> {
    let shown = String::from_utf8_lossy(key);
    let Some(entry) = entries.into_iter().find(|e| e.path == key) else {
        return Err(format!(
            "у дереві коміту немає звичайного файла з ключем {shown}"
        ));
    };
    if local_tree::COMPLEXITY.accepts(key) {
        return Ok(entry);
    }
    Err(match source_kind::code_suffix(key) {
        Some(suffix) => format!(
            "{shown}: файл коду без підтримки команди functions: суфікс {suffix}, кількість 1"
        ),
        None => format!(
            "{shown}: суфікс не входить до підтримуваних (.ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs, .rs); файл не є відомим кодом"
        ),
    })
}

/// Явно запитаний виключений файл: окрема відмова зі шляхом, причиною, суфіксом і кількістю 1.
fn reject_generated(key: &[u8], content: Option<&[u8]>) -> Result<(), String> {
    let reason = match content {
        None => generated::by_name(key).then_some(generated::Reason::Name),
        Some(bytes) => generated::classify(key, bytes),
    };
    let Some(reason) = reason else {
        return Ok(());
    };
    Err(format!(
        "{}: файл виключено як згенерований або мініфікований ({}): суфікс {}, кількість 1",
        String::from_utf8_lossy(key),
        reason.describe(),
        source_kind::code_suffix(key).unwrap_or("")
    ))
}

/// Файли Rust обробляються послідовно на потоці з великим стеком, якого вимагає допуск.
fn build_guarded(
    origin: Origin<'_>,
    files: Vec<FileInput>,
    skips: local_tree::Skips,
) -> Result<Report, String> {
    if needs_rust_worker(files.iter().map(|f| f.path.as_slice())) {
        rust_source::on_worker(|| build(origin, files, skips))
    } else {
        Ok(build(origin, files, skips))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::complexity_report::Metric;
    use crate::git_tree::{Entry, ReadError};
    use crate::test_support::file;

    fn plain(origin: Origin<'_>, files: Vec<FileInput>) -> Report {
        build(origin, files, local_tree::Skips::default())
    }

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn text(report: &Report) -> String {
        String::from_utf8(report.json.clone()).unwrap()
    }

    #[test]
    fn explicit_generated_file_is_rejected_with_reason_suffix_and_count() {
        let err = reject_generated(b"d/a.min.js", None).unwrap_err();
        assert!(err.contains("d/a.min.js") && err.contains(".js") && err.contains("кількість 1"));
        assert!(reject_generated(b"a.js", None).is_ok());
        let marked = b"// @generated\nvar a;";
        assert!(reject_generated(b"a.cjs", Some(marked)).is_err());
        // Старий суфікс із тим самим маркером лишається кандидатом.
        assert!(reject_generated(b"a.ts", Some(marked)).is_ok());
        assert!(reject_generated(b"a.min.ts", None).is_ok());
    }

    #[test]
    fn empty_inventory_is_complete_and_bytes_are_exact() {
        let report = plain(Origin::Commit(SHA), vec![]);
        assert!(report.complete);
        assert_eq!(
            text(&report),
            format!(
                "{{\"sha\":\"{SHA}\",\"source\":\"osavul\",\"methodologies\":[{{\"id\":\"ts-functions\",\"version\":1}},{{\"id\":\"js-functions\",\"version\":1}},{{\"id\":\"rust-functions\",\"version\":1}}],\"scope\":{{\"input\":\"git-tree\",\"entries\":\"regular-files\",\"suffixes\":[\".ts\",\".tsx\",\".mts\",\".cts\",\".js\",\".jsx\",\".mjs\",\".cjs\",\".rs\"],\"skipped\":{{\"unsupported\":{{}},\"generated\":{{}}}}}},\"complete\":true,\"files\":[]}}\n"
            )
        );
    }

    #[test]
    fn parsed_error_and_unreadable_files_are_distinct_states() {
        let files = vec![
            file(b"a.ts", b"function f() {}"),
            file(b"empty.ts", b"const x = 1;"),
            file(b"bad.ts", b"function ("),
            file(b"\xff.ts", b"let x = 1;"),
            FileInput {
                path: b"gone.rs".to_vec(),
                content: Err(ReadError),
            },
            file(b"utf.rs", b"\xff"),
        ];
        let report = plain(Origin::Directory, files);
        assert!(!report.complete);
        let out = text(&report);
        assert!(out.starts_with("{\"sha\":null,\"source\":\"osavul\""));
        assert!(out.contains("\"scope\":{\"input\":\"directory\""));
        assert!(out.ends_with("}\n"));
        let files: Vec<serde_json::Value> =
            serde_json::from_slice::<serde_json::Value>(&report.json).unwrap()["files"]
                .as_array()
                .unwrap()
                .clone();
        assert_eq!(
            files[0],
            serde_json::json!({
                "path": "a.ts",
                "functions": [{
                    "name": "f",
                    "nameAt": {"line": 1, "col": 10},
                    "start": {"line": 1, "col": 1},
                    "body": {"from": {"line": 1, "col": 14}, "to": {"line": 1, "col": 16}},
                    "cyclomatic": 1, "cognitive": 0, "nesting": 0, "lines": 1, "params": 0
                }],
                "outside": {"cyclomatic": 0, "cognitive": 0}
            })
        );
        assert_eq!(
            files[1],
            serde_json::json!({
                "path": "empty.ts", "functions": [],
                "outside": {"cyclomatic": 0, "cognitive": 0}
            })
        );
        let failed = |i: usize, reason: &str| {
            assert!(files[i]["functions"].is_null() && files[i]["outside"].is_null());
            assert_eq!(files[i]["error"], reason);
        };
        failed(2, "syntax-error");
        assert!(files[3]["path"].is_null());
        assert_eq!(files[3]["pathBytes"], "ff2e7473");
        assert!(files[3]["functions"].is_array());
        failed(4, "read-error");
        failed(5, "invalid-utf8");
        assert!(files[0].get("pathBytes").is_none());
    }

    #[test]
    fn control_example_attributes_scores_to_owners() {
        let src = b"export function pick(items: Item[], limit?: number) {\n  const out = [];\n  for (const item of items) {\n    if (item.ok && item.size > 0) {\n      out.push(item);\n    }\n  }\n  return out.filter((x) => x.size < (limit ?? 10));\n}\nfunction isBig(x: Item) { return x.size > 100 ? 1 : 0; }\nif (flag) start();\n";
        let report = plain(Origin::File, vec![file(b"a.ts", src)]);
        assert!(report.complete);
        let doc: serde_json::Value = serde_json::from_slice(&report.json).unwrap();
        let f = &doc["files"][0];
        let row = |i: usize| {
            let r = &f["functions"][i];
            (
                r["name"].as_str().unwrap().to_string(),
                r["cyclomatic"].as_u64().unwrap(),
                r["cognitive"].as_u64().unwrap(),
                r["nesting"].as_u64().unwrap(),
                r["lines"].as_u64().unwrap(),
                r["params"].as_u64().unwrap(),
            )
        };
        assert_eq!(f["functions"].as_array().unwrap().len(), 2);
        assert_eq!(row(0), ("pick".into(), 6, 5, 2, 9, 2));
        assert_eq!(row(1), ("isBig".into(), 2, 1, 1, 1, 1));
        assert_eq!(
            f["outside"],
            serde_json::json!({"cyclomatic": 1, "cognitive": 1})
        );
    }

    fn entry(path: &[u8]) -> Entry {
        Entry {
            path: path.to_vec(),
            oid: "0".repeat(40),
        }
    }

    #[test]
    fn file_selection_is_exact_bytes() {
        let entries = || {
            vec![
                entry(b"a b.ts"),
                entry(b"src/*.ts"),
                entry(b"x.js"),
                entry(b"x.py"),
                entry(b"notes.md"),
                entry(b"x/\xff.rs"),
            ]
        };
        assert_eq!(select(entries(), b"src/*.ts").unwrap().path, b"src/*.ts");
        assert_eq!(select(entries(), b"x/\xff.rs").unwrap().path, b"x/\xff.rs");
        for key in [&b"./a b.ts"[..], b"a  b.ts", b"src/a.ts", b"a b.TS", b""] {
            let err = select(entries(), key).unwrap_err();
            assert!(err.contains("немає звичайного файла"), "{key:?}: {err}");
        }
        assert_eq!(select(entries(), b"x.js").unwrap().path, b"x.js");
        let err = select(entries(), b"x.py").unwrap_err();
        assert!(err.contains("суфікс .py, кількість 1"), "{err}");
        let err = select(entries(), b"notes.md").unwrap_err();
        assert!(err.contains("не входить до підтримуваних"), "{err}");
        assert!(!err.contains("кількість"), "{err}");
    }

    fn corpus_files() -> Vec<FileInput> {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            entries.sort();
            for p in entries {
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.push(p);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut paths = Vec::new();
        for corpus in [
            "ts-cyclomatic",
            "ts-cognitive",
            "rust-cyclomatic",
            "rust-cognitive",
        ] {
            walk(&root.join(corpus), &mut paths);
        }
        paths
            .into_iter()
            .filter(|p| {
                let name = p.to_string_lossy();
                source_kind::SUPPORTED_SUFFIXES
                    .iter()
                    .any(|s| name.ends_with(s))
            })
            .map(|p| FileInput {
                path: p.to_string_lossy().into_owned().into_bytes(),
                content: Ok(std::fs::read(&p).unwrap()),
            })
            .chain(js_family_files().into_iter().map(|(file, _)| file))
            .collect()
    }

    /// Допущені файли корпусу `js-family` (виключені за генерацією не входять) і число записів
    /// з ручної таблиці; зіпсовані мають `None`.
    fn js_family_files() -> Vec<(FileInput, Option<usize>)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/js-family");
        let table = std::fs::read_to_string(dir.join("expected.tsv")).unwrap();
        table
            .lines()
            .skip(1)
            .filter_map(|line| {
                let cols: Vec<&str> = line.split('\t').collect();
                let (path, parse, records, class) = (cols[0], cols[1], cols[8], cols[7]);
                if class == "generated" {
                    return None;
                }
                let count = (parse == "ok").then(|| records.parse().unwrap());
                let file = FileInput {
                    path: path.as_bytes().to_vec(),
                    content: Ok(std::fs::read(dir.join(path)).unwrap()),
                };
                Some((file, count))
            })
            .collect()
    }

    #[test]
    fn js_family_function_counts_match_the_hand_table() {
        let files = js_family_files();
        assert_eq!(files.len(), 13);
        for (file, want) in &files {
            let name = String::from_utf8_lossy(&file.path).into_owned();
            match (analyze(file), want) {
                (Ok((records, _)), Some(n)) => assert_eq!(records.len(), *n, "{name}"),
                (Err(reason), None) => assert_eq!(reason, "syntax-error", "{name}"),
                (got, want) => panic!("{name}: {got:?} проти {want:?}"),
            }
        }
    }

    #[test]
    fn annotated_source_is_rejected_in_javascript_but_not_typescript() {
        let src = b"function f(x: number): number { if (x) { return 1; } return 2; }\n";
        for key in [&b"a.js"[..], b"a.jsx", b"a.mjs", b"a.cjs"] {
            let file = file(key, src);
            assert_eq!(analyze(&file).err(), Some("syntax-error"), "{key:?}");
            assert_eq!(
                describe(key, src).unwrap_err().reason(),
                "syntax-error",
                "{key:?}"
            );
        }
        for key in [&b"a.ts"[..], b"a.mts", b"a.cts"] {
            assert_eq!(analyze(&file(key, src)).unwrap().0.len(), 1, "{key:?}");
        }
    }

    #[test]
    fn javascript_records_descriptors_and_full_report_agree() {
        let src = b"function a(x) { return x; }\nconst b = (y) => y;\n";
        let f = file(b"m.mjs", src);
        let (records, _) = analyze(&f).unwrap();
        let (described, _) = analyze_described(b"m.mjs", src).unwrap();
        assert_eq!(
            described
                .iter()
                .map(|d| d.record.clone())
                .collect::<Vec<_>>(),
            records
        );
        assert_eq!(describe(b"m.mjs", src).unwrap().len(), records.len());
        let report = plain(Origin::File, vec![f]);
        assert!(report.complete);
        let doc: serde_json::Value = serde_json::from_slice(&report.json).unwrap();
        assert_eq!(doc["methodologies"][1]["id"], "js-functions");
        assert_eq!(doc["files"][0]["functions"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn keys_without_analyzer_are_not_parsed_as_typescript() {
        for key in [&b"a.py"[..], b"a.JS", b"a.TS", b"a"] {
            let file = FileInput {
                path: key.to_vec(),
                content: Ok(b"export const x = 1;\n".to_vec()),
            };
            assert_eq!(analyze(&file).err(), Some("unsupported"), "{key:?}");
            assert!(describe(key, b"").is_err());
            assert!(analyze_described(key, b"").is_err());
        }
    }

    #[test]
    fn owners_and_outside_sum_to_file_scores_on_every_corpus_file() {
        let files = corpus_files();
        assert!(files.len() >= 8, "корпус не знайдено: {}", files.len());
        let mut parsed = 0;
        rust_source::on_worker(|| {
            for f in &files {
                let content = f.content.as_ref().unwrap();
                let name = String::from_utf8_lossy(&f.path).into_owned();
                let cy = Metric::Cyclomatic.score(&f.path, content);
                let cg = Metric::Cognitive.score(&f.path, content);
                match analyze(f) {
                    Ok((records, outside)) => {
                        let sum_cy: u64 =
                            records.iter().map(|r| r.cyclomatic).sum::<u64>() + outside.cyclomatic;
                        let sum_cg: u64 =
                            records.iter().map(|r| r.cognitive).sum::<u64>() + outside.cognitive;
                        assert_eq!(Ok(sum_cy), cy, "cyclomatic {name}");
                        assert_eq!(Ok(sum_cg), cg, "cognitive {name}");
                        parsed += 1;
                    }
                    Err(reason) => {
                        assert_eq!(cy.map_err(|e| e.reason()), Err(reason), "{name}");
                        assert_eq!(cg.map_err(|e| e.reason()), Err(reason), "{name}");
                    }
                }
            }
        })
        .unwrap();
        assert!(parsed >= 8, "розібрано лише {parsed}");
    }
}
