//! Рейтинг функцій для рефакторингу: складність функції (`cognitive`) × частота змін її файла.
//!
//! Записи функцій дає спільний аналіз `functions`, частоти — `git_history`; тут лише відбір,
//! добуток, порядок і серіалізація.

use std::collections::BTreeSet;
use std::ffi::OsString;

use serde::Serialize;

use crate::complexity_report::{
    FileInput, Methodology, RUST_SUFFIXES, Report, Scope, git_inputs, path_fields,
};
use crate::function_metrics::FunctionRecord;
use crate::functions_report::{FunctionJson, analyze, function_json};
use crate::git_history;
use crate::local_tree;
use crate::rust_source;

pub const DEFAULT_DAYS: u64 = 90;
pub const DEFAULT_LIMIT: u64 = 20;

#[derive(Debug, PartialEq, Eq)]
pub struct Options {
    pub rev: String,
    pub days: u64,
    pub limit: u64,
}

/// Розбирає аргументи після `hotspots`: ревізія, далі `--days` і `--limit` щонайбільше по разу.
pub fn parse_options(args: &[OsString]) -> Option<Options> {
    let (rev, rest) = args.split_first()?;
    let rev = rev.to_str()?;
    if rev.starts_with("--") {
        return None;
    }
    let (mut days, mut limit) = (None, None);
    for pair in rest.chunks(2) {
        let [opt, value] = pair else { return None };
        let slot = match opt.to_str()? {
            "--days" => &mut days,
            "--limit" => &mut limit,
            _ => return None,
        };
        if slot.is_some() {
            return None;
        }
        *slot = Some(parse_positive(value.to_str()?)?);
    }
    Some(Options {
        rev: rev.to_string(),
        days: days.unwrap_or(DEFAULT_DAYS),
        limit: limit.unwrap_or(DEFAULT_LIMIT),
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
struct Document<'a> {
    sha: &'a str,
    source: &'static str,
    methodologies: Vec<Methodology>,
    scope: Scope,
    complete: bool,
    window: WindowJson,
    ranked: u64,
    hotspots: Vec<Hotspot<'a>>,
    unparsed: Vec<Unparsed>,
}

/// Рейтинг ревізії. `Err` — фатальна відмова (аргументи, Git, неповна історія).
pub fn measure(options: &Options) -> Result<Report, String> {
    let (sha, files) = git_inputs(&options.rev, &local_tree::LOC)?;
    let analyzed = if files.iter().any(|f| f.path.ends_with(b".rs")) {
        rust_source::on_worker(|| analyze_files(files))?
    } else {
        analyze_files(files)
    };
    build(&sha, options, analyzed)
}

struct Analyzed {
    path: Vec<u8>,
    outcome: Result<Vec<FunctionRecord>, &'static str>,
}

fn analyze_files(files: Vec<FileInput>) -> Vec<Analyzed> {
    files
        .into_iter()
        .map(|file| Analyzed {
            outcome: analyze(&file).map(|(records, _)| records),
            path: file.path,
        })
        .collect()
}

fn build(sha: &str, options: &Options, files: Vec<Analyzed>) -> Result<Report, String> {
    struct Candidate<'a> {
        path: &'a [u8],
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
                for record in records {
                    if record.cognitive > 0 && !record.draft.test {
                        candidates.push(Candidate {
                            path: &file.path,
                            record,
                        });
                    }
                }
            }
        }
    }
    let paths: Vec<Vec<u8>> = candidates
        .iter()
        .map(|c| c.path.to_vec())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let history = git_history::analyze(sha, options.days, &paths)?;

    let mut ranked: Vec<(Candidate, u64, u128)> = candidates
        .into_iter()
        .filter_map(|c| {
            let changes = *history.changes.get(c.path)?;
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
    let complete = unparsed.is_empty();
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
            Methodology::new("rust-functions", 1),
            Methodology::new("hotspots", 1),
        ],
        scope: Scope::new("git-tree", &RUST_SUFFIXES),
        complete,
        window: WindowJson {
            days: history.window.days,
            from: history.window.from,
            to: history.window.to,
            commits: history.window.commits,
        },
        ranked: total,
        hotspots,
        unparsed,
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
    if name.ends_with(b".rs") {
        return dirs.contains(&&b"tests"[..]);
    }
    [&b".test.ts"[..], b".test.tsx", b".spec.ts", b".spec.tsx"]
        .iter()
        .any(|s| name.ends_with(s))
        || dirs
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
        ] {
            assert!(!is_test_path(path.as_bytes()), "{path}");
        }
    }
}
