//! Рейтинг функцій для рефакторингу: складність функції (`cognitive`) × частота змін її файла
//! (рівень `file`) або самої функції (рівень `function`).
//!
//! Записи функцій дає спільний аналіз `functions`, частоти — `git_history`; тут лише відбір,
//! добуток, порядок і серіалізація.

use std::collections::BTreeSet;
use std::ffi::OsString;

use serde::Serialize;

use crate::complexity_report::{FileInput, Methodology, Report, Scope, git_inputs, path_fields};
use crate::function_metrics::{FunctionRecord, Pos};
use crate::functions_report::{
    FunctionJson, analyze, analyze_described, function_json, needs_rust_worker,
};
use crate::git_history::{self, FnTarget};
use crate::local_tree;
use crate::rust_source;
use crate::source_kind::{self, Lang, Measure};

pub const DEFAULT_DAYS: u64 = 90;
pub const DEFAULT_LIMIT: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    File,
    Function,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Options {
    pub rev: String,
    pub days: u64,
    pub limit: u64,
    pub level: Level,
    /// Рівень указано опцією: тільки тоді звіт містить `changesLevel`.
    pub level_explicit: bool,
}

pub fn parse_options(args: &[OsString]) -> Option<Options> {
    let (rev, rest) = args.split_first()?;
    let rev = rev.to_str()?;
    if rev.starts_with("--") {
        return None;
    }
    let (mut days, mut limit, mut level) = (None, None, None);
    for pair in rest.chunks(2) {
        let [opt, value] = pair else { return None };
        let value = value.to_str()?;
        match opt.to_str()? {
            "--days" if days.is_none() => days = Some(parse_positive(value)?),
            "--limit" if limit.is_none() => limit = Some(parse_positive(value)?),
            "--changes-level" if level.is_none() => {
                level = Some(match value {
                    "file" => Level::File,
                    "function" => Level::Function,
                    _ => return None,
                });
            }
            _ => return None,
        }
    }
    Some(Options {
        rev: rev.to_string(),
        days: days.unwrap_or(DEFAULT_DAYS),
        limit: limit.unwrap_or(DEFAULT_LIMIT),
        level: level.unwrap_or(Level::File),
        level_explicit: level.is_some(),
    })
}

/// Десяткове ціле від 1 без знака; переповнення `u64` — відмова, а не інше число.
fn parse_positive(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>().ok().filter(|n| *n >= 1)
}

#[derive(Serialize)]
struct WindowJson {
    days: u64,
    from: i64,
    to: i64,
    commits: u64,
}

#[derive(Serialize)]
struct Hotspot<'a> {
    path: Option<String>,
    #[serde(rename = "pathBytes", skip_serializing_if = "Option::is_none")]
    path_bytes: Option<String>,
    #[serde(flatten)]
    function: FunctionJson<'a>,
    changes: u64,
    // u128: добуток двох u64 завжди точний.
    score: u128,
}

#[derive(Serialize)]
struct Unparsed {
    path: Option<String>,
    #[serde(rename = "pathBytes", skip_serializing_if = "Option::is_none")]
    path_bytes: Option<String>,
    error: &'static str,
}

#[derive(Serialize)]
struct HistoryIssueJson {
    path: Option<String>,
    #[serde(rename = "pathBytes", skip_serializing_if = "Option::is_none")]
    path_bytes: Option<String>,
    #[serde(rename = "nameAt")]
    name_at: Pos,
    start: Pos,
    child: String,
    parent: String,
    #[serde(rename = "historicalPath")]
    historical_path: Option<String>,
    #[serde(
        rename = "historicalPathBytes",
        skip_serializing_if = "Option::is_none"
    )]
    historical_path_bytes: Option<String>,
    reason: &'static str,
}

#[derive(Serialize)]
struct Document<'a> {
    sha: &'a str,
    source: &'static str,
    methodologies: Vec<Methodology>,
    scope: Scope,
    complete: bool,
    #[serde(rename = "changesLevel", skip_serializing_if = "Option::is_none")]
    changes_level: Option<&'static str>,
    window: WindowJson,
    ranked: u64,
    hotspots: Vec<Hotspot<'a>>,
    unparsed: Vec<Unparsed>,
    #[serde(rename = "historyIssues", skip_serializing_if = "Option::is_none")]
    history_issues: Option<Vec<HistoryIssueJson>>,
}

/// Рейтинг ревізії. `Err` — фатальна відмова (аргументи, Git, неповна історія).
pub fn measure(options: &Options) -> Result<Report, String> {
    let (sha, files, skips) = git_inputs(&options.rev, &local_tree::COMPLEXITY)?;
    let level = options.level;
    let analyzed = if needs_rust_worker(files.iter().map(|f| f.path.as_slice())) {
        rust_source::on_worker(|| analyze_files(files, level))?
    } else {
        analyze_files(files, level)
    };
    build(&sha, options, analyzed, skips)
}

struct Analyzed {
    path: Vec<u8>,
    outcome: Result<Vec<FunctionRecord>, &'static str>,
}

/// Порядок записів збігається з `functions`; опис потрібен лише рівню `function` для перевірки
/// того самого порядку індексів цілей.
fn analyze_files(files: Vec<FileInput>, level: Level) -> Vec<Analyzed> {
    files
        .into_iter()
        .map(|file| Analyzed {
            outcome: match level {
                Level::File => analyze(&file).map(|(records, _)| records),
                Level::Function => file
                    .content
                    .as_ref()
                    .map_err(|e| e.reason())
                    .and_then(|content| {
                        analyze_described(&file.path, content).map_err(|e| e.reason())
                    })
                    .map(|(described, _)| described.into_iter().map(|d| d.record).collect()),
            },
            path: file.path,
        })
        .collect()
}

fn build(
    sha: &str,
    options: &Options,
    files: Vec<Analyzed>,
    skips: local_tree::Skips,
) -> Result<Report, String> {
    struct Candidate<'a> {
        path: &'a [u8],
        /// Індекс запису в списку `functions` свого файла.
        index: usize,
        record: &'a FunctionRecord,
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut unparsed: Vec<(&[u8], &'static str)> = Vec::new();
    for file in &files {
        match &file.outcome {
            Err(reason) => unparsed.push((&file.path, reason)),
            Ok(records) => {
                if is_test_path(&file.path) {
                    continue;
                }
                for (index, record) in records.iter().enumerate() {
                    if record.cognitive > 0 && !record.draft.test {
                        candidates.push(Candidate {
                            path: &file.path,
                            index,
                            record,
                        });
                    }
                }
            }
        }
    }
    // Лічильник кожного кандидата (за `None` ціль виключена з рейтингу) і вікно.
    let (window, counts, issues): (_, Vec<Option<u64>>, Vec<HistoryIssueJson>) = match options.level
    {
        Level::File => {
            let paths: Vec<Vec<u8>> = candidates
                .iter()
                .map(|c| c.path.to_vec())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let history = git_history::analyze(sha, options.days, &paths)?;
            let counts = candidates
                .iter()
                .map(|c| history.changes.get(c.path).copied())
                .collect();
            (history.window, counts, Vec::new())
        }
        Level::Function => {
            let targets: Vec<FnTarget> = candidates
                .iter()
                .map(|c| FnTarget {
                    path: c.path.to_vec(),
                    index: c.index,
                })
                .collect();
            let history = git_history::analyze_functions(sha, options.days, &targets)?;
            let mut issues: Vec<_> = history.issues.iter().collect();
            // Порядок публікації — за байтами, до перетворення шляхів на JSON.
            issues.sort_by(|a, b| {
                let (ca, cb) = (&candidates[a.target], &candidates[b.target]);
                ca.path
                    .cmp(cb.path)
                    .then(ca.record.draft.name_at.cmp(&cb.record.draft.name_at))
                    .then(ca.record.draft.start.cmp(&cb.record.draft.start))
                    .then(a.child.cmp(&b.child))
                    .then(a.parent.cmp(&b.parent))
                    .then(a.historical_path.cmp(&b.historical_path))
                    .then(a.reason.cmp(b.reason))
            });
            let mut published: Vec<HistoryIssueJson> = Vec::new();
            let mut last: Option<&git_history::FnIssue> = None;
            for issue in issues {
                if last == Some(issue) {
                    continue;
                }
                last = Some(issue);
                let c = &candidates[issue.target];
                let (path, path_bytes) = path_fields(c.path);
                let (historical_path, historical_path_bytes) = path_fields(&issue.historical_path);
                published.push(HistoryIssueJson {
                    path,
                    path_bytes,
                    name_at: c.record.draft.name_at,
                    start: c.record.draft.start,
                    child: issue.child.clone(),
                    parent: issue.parent.clone(),
                    historical_path,
                    historical_path_bytes,
                    reason: issue.reason,
                });
            }
            (history.window, history.changes, published)
        }
    };

    let mut ranked: Vec<(Candidate, u64, u128)> = candidates
        .into_iter()
        .zip(counts)
        .filter_map(|(c, changes)| {
            let changes = changes?;
            let score = u128::from(c.record.cognitive) * u128::from(changes);
            (score > 0).then_some((c, changes, score))
        })
        .collect();
    // Стабільне сортування зберігає порядок записів `functions` за повної рівності ключів.
    ranked.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then(b.0.record.cognitive.cmp(&a.0.record.cognitive))
            .then(a.0.path.cmp(b.0.path))
            .then(a.0.record.draft.name_at.cmp(&b.0.record.draft.name_at))
    });
    let total = ranked.len() as u64;
    let take = usize::try_from(options.limit).unwrap_or(usize::MAX);
    let hotspots = ranked
        .iter()
        .take(take)
        .map(|(c, changes, score)| {
            let (path, path_bytes) = path_fields(c.path);
            Hotspot {
                path,
                path_bytes,
                function: function_json(c.record),
                changes: *changes,
                score: *score,
            }
        })
        .collect();
    unparsed.sort_by(|a, b| a.0.cmp(b.0));
    let complete = unparsed.is_empty() && issues.is_empty();
    let unparsed = unparsed
        .into_iter()
        .map(|(path, error)| {
            let (path, path_bytes) = path_fields(path);
            Unparsed {
                path,
                path_bytes,
                error,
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
            match options.level {
                Level::File => Methodology::new("hotspots", 1),
                Level::Function => Methodology::new("hotspots-function", 1),
            },
        ],
        scope: Scope::new("git-tree", source_kind::suffixes(Measure::Hotspots), skips),
        complete,
        changes_level: options.level_explicit.then_some(match options.level {
            Level::File => "file",
            Level::Function => "function",
        }),
        window: WindowJson {
            days: window.days,
            from: window.from,
            to: window.to,
            commits: window.commits,
        },
        ranked: total,
        hotspots,
        unparsed,
        history_issues: (options.level == Level::Function).then_some(issues),
    };
    let mut json =
        serde_json::to_vec(&doc).expect("серіалізація звіту не може завершитись помилкою");
    json.push(b'\n');
    Ok(Report { json, complete })
}

/// Тестові файли за шляхом: TypeScript за іменем чи текою, Rust — лише під текою `tests`.
/// Тестові функції Rust усередині інших файлів відсіює ознака запису.
fn is_test_path(path: &[u8]) -> bool {
    let mut parts = path.split(|b| *b == b'/');
    let name = parts.next_back().unwrap_or_default();
    let dirs: Vec<&[u8]> = parts.collect();
    match source_kind::language_of(name) {
        Some(Lang::Rust) => return dirs.contains(&&b"tests"[..]),
        Some(Lang::TypeScript | Lang::JavaScript) => {}
        // Для коду без аналізатора тестових шляхів не визначено; такі ключі сюди не доходять.
        None => return false,
    }
    source_kind::TS_JS_SUFFIXES.iter().any(|suffix| {
        [".test", ".spec"].iter().any(|infix| {
            name.strip_suffix(suffix.as_bytes())
                .is_some_and(|stem| stem.ends_with(infix.as_bytes()))
        })
    }) || dirs
        .iter()
        .any(|d| matches!(*d, b"tests" | b"test" | b"__tests__"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn options_accept_both_orders_and_defaults() {
        let default = parse_options(&args(&["HEAD"])).unwrap();
        assert_eq!((default.days, default.limit), (90, 20));
        assert_eq!(
            (default.level, default.level_explicit),
            (Level::File, false)
        );
        let explicit = parse_options(&args(&["HEAD", "--changes-level", "file"])).unwrap();
        assert_eq!(
            (explicit.level, explicit.level_explicit),
            (Level::File, true)
        );
        let function = parse_options(&args(&[
            "HEAD",
            "--limit",
            "3",
            "--changes-level",
            "function",
            "--days",
            "4",
        ]))
        .unwrap();
        assert_eq!(
            (
                function.level,
                function.level_explicit,
                function.days,
                function.limit
            ),
            (Level::Function, true, 4, 3)
        );
        let a = parse_options(&args(&["HEAD", "--days", "5", "--limit", "7"])).unwrap();
        let b = parse_options(&args(&["HEAD", "--limit", "7", "--days", "5"])).unwrap();
        assert_eq!(a, b);
        assert_eq!((a.days, a.limit), (5, 7));
    }

    #[test]
    fn options_reject_malformed_input() {
        let bad: &[&[&str]] = &[
            &[],
            &["--days", "5", "HEAD"],
            &["HEAD", "--days"],
            &["HEAD", "--days", "0"],
            &["HEAD", "--limit", "-1"],
            &["HEAD", "--limit", "+1"],
            &["HEAD", "--days", "1.5"],
            &["HEAD", "--days", ""],
            &["HEAD", "--days", "18446744073709551616"],
            &["HEAD", "--days", "1", "--days", "2"],
            &["HEAD", "--changes-level"],
            &["HEAD", "--changes-level", "files"],
            &["HEAD", "--changes-level", "File"],
            &["HEAD", "--changes-level", ""],
            &[
                "HEAD",
                "--changes-level",
                "file",
                "--changes-level",
                "function",
            ],
            &["HEAD", "--path", "x"],
            &["HEAD", "--file", "x"],
            &["HEAD", "extra"],
            &["HEAD", "--days", "1", "extra"],
        ];
        for case in bad {
            assert_eq!(parse_options(&args(case)), None, "{case:?}");
        }
        assert!(parse_options(&args(&["HEAD", "--days", "18446744073709551615"])).is_some());
    }

    #[test]
    fn test_paths_follow_the_agreed_patterns() {
        for path in [
            "a.test.ts",
            "src/a.spec.tsx",
            "tests/a.ts",
            "x/test/a.ts",
            "x/__tests__/y/a.tsx",
            "tests/a.rs",
            "x/tests/y.rs",
            "a.test.tsx",
            "a.spec.ts",
            "a.test.js",
            "a.spec.jsx",
            "a.test.mjs",
            "a.spec.cjs",
            "a.test.mts",
            "a.spec.cts",
            "tests/a.js",
            "x/test/a.mjs",
            "x/__tests__/a.cts",
        ] {
            assert!(is_test_path(path.as_bytes()), "{path}");
        }
        for path in [
            "latest.ts",
            "src/contest/a.ts",
            "src/tests.ts",
            "src/test.ts",
            "a.tests.ts",
            "src/test/a.rs",
            "src/tests.rs",
            "src/__tests__/a.rs",
            "Tests/a.ts",
            "a.tests.js",
            "src/test.mjs",
            "a.test.d.mts",
            "src/contest/a.cjs",
        ] {
            assert!(!is_test_path(path.as_bytes()), "{path}");
        }
    }
}
