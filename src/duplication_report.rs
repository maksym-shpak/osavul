//! Звіт дублювання сімейства JS/TS і `.rs` (методики `ts-duplication` 3 і `rust-duplication` 1)
//! для коміту чи диска.

use std::path::Path;

use serde::Serialize;

use crate::complexity_report::{
    FileInput, Methodology, Origin, Report, Scope, git_inputs, local_inputs, path_fields,
};
use crate::rust_duplication;
use crate::source_kind::{self, Lang, Measure};
use crate::ts_duplication::{self, Prepared};

#[derive(Serialize)]
struct FileRecord {
    path: Option<String>,
    #[serde(rename = "pathBytes", skip_serializing_if = "Option::is_none")]
    path_bytes: Option<String>,
    lines: Option<u64>,
    #[serde(rename = "duplicatedLines")]
    duplicated_lines: Option<u64>,
    #[serde(rename = "duplicatedBlocks")]
    duplicated_blocks: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'static str>,
}

#[derive(Serialize)]
struct Block {
    path: Option<String>,
    #[serde(rename = "pathBytes", skip_serializing_if = "Option::is_none")]
    path_bytes: Option<String>,
    #[serde(rename = "startLine")]
    start_line: usize,
    #[serde(rename = "endLine")]
    end_line: usize,
}

#[derive(Serialize)]
struct CloneGroup {
    blocks: Vec<Block>,
}

/// Для порожнього інвентарю — ціле `0`, інакше число з одним десятковим знаком.
#[derive(Serialize)]
#[serde(untagged)]
enum Density {
    Zero(u64),
    Percent(f64),
}

#[derive(Serialize)]
struct Total {
    lines: u64,
    #[serde(rename = "duplicatedLines")]
    duplicated_lines: u64,
    #[serde(rename = "duplicatedBlocks")]
    duplicated_blocks: u64,
    #[serde(rename = "duplicatedFiles")]
    duplicated_files: u64,
    density: Density,
}

#[derive(Serialize)]
struct Document<'a> {
    sha: Option<&'a str>,
    source: &'static str,
    methodologies: Vec<Methodology>,
    scope: Scope,
    complete: bool,
    files: Vec<FileRecord>,
    duplications: Vec<CloneGroup>,
    total: Option<Total>,
}

/// Десяті частки відсотка з округленням точної половини вгору (ціла арифметика).
pub(crate) fn density_tenths(duplicated: u64, lines: u64) -> u64 {
    let (d, l) = (u128::from(duplicated), u128::from(lines));
    ((2000 * d + l) / (2 * l)) as u64
}

/// Розмір об'єднання включних діапазонів `(початок, кінець)`.
fn union_len(mut ranges: Vec<(usize, usize)>) -> u64 {
    ranges.sort_unstable();
    let mut total = 0u64;
    let mut covered_to: Option<usize> = None;
    for (start, end) in ranges {
        let from = covered_to.map_or(start, |c| start.max(c + 1));
        if end >= from {
            total += (end - from + 1) as u64;
            covered_to = Some(end);
        }
    }
    total
}

pub(crate) struct Contribution {
    pub lines: u64,
    pub duplicated_lines: u64,
    pub duplicated_blocks: u64,
}

pub(crate) struct Analysis {
    /// За порядком входу: внесок або причина відмови файла.
    pub files: Vec<Result<Contribution, &'static str>>,
    /// Групи з однобазовими включними межами `(індекс файла, початок, кінець)` у канонічному
    /// порядку: входження за байтами шляху й межами, групи за послідовністю входжень.
    pub groups: Vec<Vec<(usize, usize, usize)>>,
    pub lines: u64,
    pub duplicated_lines: u64,
    pub duplicated_blocks: u64,
    pub duplicated_files: u64,
}

impl Analysis {
    /// Порожній результат для боку, аналіз якого неможливий (фатальна відмова).
    pub(crate) fn empty() -> Self {
        Analysis {
            files: Vec::new(),
            groups: Vec::new(),
            lines: 0,
            duplicated_lines: 0,
            duplicated_blocks: 0,
            duplicated_files: 0,
        }
    }
}

/// Аналіз на потоці з великим стеком, якщо є `.rs` (допуск Rust розрахований на нього).
/// `Err` — потік не створено; це фатальна відмова боку, а не помилка файла.
pub(crate) fn analyze_guarded(files: &[FileInput]) -> Result<Analysis, String> {
    if files.iter().any(|f| is_rust(&f.path)) {
        crate::rust_source::on_worker(|| analyze(files))
    } else {
        Ok(analyze(files))
    }
}

fn build_guarded(
    origin: Origin<'_>,
    files: Vec<FileInput>,
    skips: crate::local_tree::Skips,
) -> Result<Report, String> {
    let analysis = analyze_guarded(&files)?;
    Ok(build_with(origin, files, analysis, skips))
}

fn is_rust(path: &[u8]) -> bool {
    source_kind::language_of(path) == Some(Lang::Rust)
}

fn methodologies() -> Vec<Methodology> {
    // Усе сімейство JS/TS публікує одну методику: мови TypeScript і JavaScript не розділяються.
    let langs = source_kind::languages(Measure::Duplication);
    let mut out: Vec<Methodology> = Vec::new();
    if langs
        .iter()
        .any(|l| matches!(l, Lang::TypeScript | Lang::JavaScript))
    {
        out.push(Methodology::new("ts-duplication", 3));
    }
    if langs.contains(&Lang::Rust) {
        out.push(Methodology::new("rust-duplication", 1));
    }
    out
}

/// Готує файли, шукає групи спільно серед успішних і рахує внески. Відомі суми охоплюють лише
/// успішні файли, тож для неповного входу вони не дорівнюють публічному `total`.
pub(crate) fn analyze(files: &[FileInput]) -> Analysis {
    let prepared: Vec<Result<Prepared, &'static str>> = files
        .iter()
        .map(
            |file| match (&file.content, source_kind::language_of(&file.path)) {
                (Err(e), _) => Err(e.reason()),
                (Ok(content), Some(Lang::Rust)) => {
                    rust_duplication::prepare(content).map_err(|e| e.reason())
                }
                (Ok(content), Some(Lang::TypeScript | Lang::JavaScript)) => {
                    ts_duplication::prepare(&file.path, content).map_err(|e| e.reason())
                }
                (Ok(_), None) => Err("unsupported"),
            },
        )
        .collect();

    // Дублі шукаються окремо серед усього сімейства JS/TS і серед `.rs`: `sets[k].0[i]` — індекс у `files`
    // для i-го успішного файла набору, `sets[k].1[i]` — його підготовлені дані.
    let mut sets: [(Vec<usize>, Vec<&Prepared>); 2] = Default::default();
    for (i, p) in prepared.iter().enumerate() {
        if let Ok(p) = p {
            let set = &mut sets[usize::from(is_rust(&files[i].path))];
            set.0.push(i);
            set.1.push(p);
        }
    }

    let mut groups: Vec<Vec<(usize, usize, usize)>> = Vec::new();
    for (ok, refs) in &sets {
        for g in ts_duplication::find_groups(refs) {
            let mut blocks: Vec<(usize, usize, usize)> = g
                .occurrences
                .iter()
                .map(|o| (ok[o.file], o.start_line + 1, o.end_line + 1))
                .collect();
            blocks.sort_by(|a, b| {
                files[a.0]
                    .path
                    .cmp(&files[b.0].path)
                    .then(a.1.cmp(&b.1))
                    .then(a.2.cmp(&b.2))
            });
            groups.push(blocks);
        }
    }
    let key = |b: &(usize, usize, usize)| (files[b.0].path.clone(), b.1, b.2);
    groups.sort_by(|a, b| a.iter().map(key).cmp(b.iter().map(key)));

    let mut blocks_of: Vec<u64> = vec![0; files.len()];
    let mut ranges_of: Vec<Vec<(usize, usize)>> = vec![Vec::new(); files.len()];
    for &(file, start, end) in groups.iter().flatten() {
        blocks_of[file] += 1;
        ranges_of[file].push((start, end));
    }

    let mut analysis = Analysis {
        files: Vec::with_capacity(files.len()),
        groups,
        lines: 0,
        duplicated_lines: 0,
        duplicated_blocks: 0,
        duplicated_files: 0,
    };
    for (i, p) in prepared.iter().enumerate() {
        match p {
            Ok(p) => {
                let dup = union_len(std::mem::take(&mut ranges_of[i]));
                analysis.lines += p.lines;
                analysis.duplicated_lines += dup;
                analysis.duplicated_blocks += blocks_of[i];
                analysis.duplicated_files += u64::from(blocks_of[i] > 0);
                analysis.files.push(Ok(Contribution {
                    lines: p.lines,
                    duplicated_lines: dup,
                    duplicated_blocks: blocks_of[i],
                }));
            }
            Err(reason) => analysis.files.push(Err(reason)),
        }
    }
    analysis
}

/// Будує звіт із готових даних. Порядок `files` збігається з порядком входу.
///
/// Файл, який не вдалося прочитати чи розібрати, дістає `null` у числах і причину в `error`, а
/// `complete` і `total` стають `false` та `null`. Решта файлів однаково беруть участь у пошуку
/// дублів.
fn build_with(
    origin: Origin<'_>,
    files: Vec<FileInput>,
    analysis: Analysis,
    skips: crate::local_tree::Skips,
) -> Report {
    let (sha, input) = origin.fields();
    let complete = analysis.files.iter().all(Result::is_ok);
    let groups = &analysis.groups;

    let mut total = Total {
        lines: analysis.lines,
        duplicated_lines: analysis.duplicated_lines,
        duplicated_blocks: analysis.duplicated_blocks,
        duplicated_files: analysis.duplicated_files,
        density: Density::Zero(0),
    };
    let mut records = Vec::with_capacity(files.len());
    for (file, outcome) in files.iter().zip(&analysis.files) {
        let (path, path_bytes) = path_fields(&file.path);
        records.push(match outcome {
            Ok(c) => FileRecord {
                path,
                path_bytes,
                lines: Some(c.lines),
                duplicated_lines: Some(c.duplicated_lines),
                duplicated_blocks: Some(c.duplicated_blocks),
                error: None,
            },
            Err(reason) => FileRecord {
                path,
                path_bytes,
                lines: None,
                duplicated_lines: None,
                duplicated_blocks: None,
                error: Some(reason),
            },
        });
    }
    if complete && !files.is_empty() {
        let tenths = density_tenths(total.duplicated_lines, total.lines);
        total.density = Density::Percent(tenths as f64 / 10.0);
    }

    let duplications = groups
        .iter()
        .map(|g| CloneGroup {
            blocks: g
                .iter()
                .map(|&(file, start_line, end_line)| {
                    let (path, path_bytes) = path_fields(&files[file].path);
                    Block {
                        path,
                        path_bytes,
                        start_line,
                        end_line,
                    }
                })
                .collect(),
        })
        .collect();

    let doc = Document {
        sha,
        source: "osavul",
        methodologies: methodologies(),
        scope: Scope::new(input, source_kind::suffixes(Measure::Duplication), skips),
        complete,
        files: records,
        duplications,
        total: complete.then_some(total),
    };
    let mut json =
        serde_json::to_vec(&doc).expect("серіалізація звіту не може завершитись помилкою");
    json.push(b'\n');
    Report { json, complete }
}

/// Звіт дублювання коміту `rev`. `Err` — фатальна відмова до отримання звіту.
pub fn measure(rev: &str) -> Result<Report, String> {
    let (sha, files, skips) = git_inputs(rev, &crate::local_tree::COMPLEXITY)?;
    build_guarded(Origin::Commit(&sha), files, skips)
}

/// Звіт дублювання поточного вмісту файла або теки на диску.
pub fn measure_local(path: &Path) -> Result<Report, String> {
    let (kind, files, skips) = local_inputs(path, &crate::local_tree::COMPLEXITY)?;
    build_guarded(kind.into(), files, skips)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guarded(origin: Origin<'_>, files: Vec<FileInput>) -> Result<Report, String> {
        build_guarded(origin, files, crate::local_tree::Skips::default())
    }
    use crate::git_tree::ReadError;
    use crate::test_support::file;

    fn json(report: &Report) -> serde_json::Value {
        serde_json::from_slice(&report.json).unwrap()
    }

    fn text(report: &Report) -> String {
        String::from_utf8(report.json.clone()).unwrap()
    }

    /// Десять рядків по десять токенів; `tag` відрізняє блоки між собою.
    fn block(tag: &str) -> String {
        (0..10)
            .map(|i| format!("{tag}{i} = b{i} + c{i} + d{i} + e{i};\n"))
            .collect()
    }

    fn jsx_file(text: &str, blank: bool) -> String {
        let names = ["Aa", "Bb", "Cc", "Dd", "Ee", "Ff", "Gg", "Hh", "Ii", "Jj"];
        let mut lines = vec!["const v = <>".to_owned()];
        for n in names {
            lines.push(format!("<{n} id=\"1\" k=\"2\">{text}</{n}>"));
            if blank && n == "Ee" {
                lines.push(String::new());
            }
        }
        lines.push("</>;".to_owned());
        lines.join("\n")
    }

    #[test]
    fn js_and_ts_share_groups_and_rust_stays_apart() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/js-family");
        let (ts, js) = (
            std::fs::read(dir.join("clone.ts")).unwrap(),
            std::fs::read(dir.join("clone.js")).unwrap(),
        );
        let report = guarded(
            Origin::Directory,
            vec![
                file(b"clone.ts", &ts),
                file(b"clone.js", &js),
                file(b"clone.rs", rust_block("a").as_bytes()),
            ],
        )
        .expect("звіт побудовано");
        let v = json(&report);
        let dups = v["duplications"].as_array().unwrap();
        assert_eq!(dups.len(), 1);
        let blocks: Vec<_> = dups[0]["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["path"].as_str().unwrap(),
                    b["startLine"].as_u64(),
                    b["endLine"].as_u64(),
                )
            })
            .collect();
        assert_eq!(
            blocks,
            [
                ("clone.js", Some(1), Some(10)),
                ("clone.ts", Some(1), Some(10))
            ]
        );
        assert_eq!(v["files"][0]["lines"], 11);
        assert_eq!(v["files"][0]["duplicatedLines"], 10);
        assert_eq!(v["files"][2]["duplicatedLines"], 0);
        assert_eq!(v["methodologies"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn jsx_clones_differ_only_by_text() {
        let a = jsx_file("one", false);
        let b = jsx_file("two", false);
        let report = guarded(
            Origin::Directory,
            vec![file(b"a.tsx", a.as_bytes()), file(b"b.tsx", b.as_bytes())],
        )
        .expect("звіт побудовано");
        let v = json(&report);
        let dups = v["duplications"].as_array().unwrap();
        assert_eq!(dups.len(), 1);
        let blocks = dups[0]["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        for blk in blocks {
            assert_eq!(
                (blk["startLine"].as_u64(), blk["endLine"].as_u64()),
                (Some(1), Some(12))
            );
        }
        assert_eq!(v["total"]["duplicatedLines"], 24);
    }

    #[test]
    fn blank_line_between_elements_shifts_range_keeps_group() {
        let a = jsx_file("one", false);
        let b = jsx_file("two", true);
        let report = guarded(
            Origin::Directory,
            vec![file(b"a.tsx", a.as_bytes()), file(b"b.tsx", b.as_bytes())],
        )
        .expect("звіт побудовано");
        let v = json(&report);
        let blocks = v["duplications"][0]["blocks"].as_array().unwrap();
        assert_eq!(blocks[0]["endLine"], 12);
        assert_eq!(blocks[1]["endLine"], 13);
        assert_eq!(v["duplications"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn renamed_tags_or_attribute_remove_the_clone() {
        let a = jsx_file("one", false);
        let tags = a
            .replace("Aa", "Zz")
            .replace("Bb", "Yy")
            .replace("Cc", "Xx")
            .replace("Dd", "Ww")
            .replace("Ee", "Vv")
            .replace("Ff", "Uu")
            .replace("Gg", "Tt")
            .replace("Hh", "Ss")
            .replace("Ii", "Rr")
            .replace("Jj", "Qq");
        let attrs = a.replace("k=", "m=");
        for other in [tags, attrs] {
            let report = guarded(
                Origin::Directory,
                vec![
                    file(b"a.tsx", a.as_bytes()),
                    file(b"b.tsx", other.as_bytes()),
                ],
            )
            .expect("звіт побудовано");
            assert_eq!(json(&report)["duplications"].as_array().unwrap().len(), 0);
        }
    }

    #[test]
    fn empty_inventory_has_exact_bytes() {
        let report = guarded(Origin::Directory, vec![]).expect("звіт побудовано");
        assert!(report.complete);
        assert_eq!(
            text(&report),
            "{\"sha\":null,\"source\":\"osavul\",\"methodologies\":[{\"id\":\"ts-duplication\",\"version\":3},{\"id\":\"rust-duplication\",\"version\":1}],\"scope\":{\"input\":\"directory\",\"entries\":\"regular-files\",\"suffixes\":[\".ts\",\".tsx\",\".mts\",\".cts\",\".js\",\".jsx\",\".mjs\",\".cjs\",\".rs\"],\"skipped\":{\"unsupported\":{},\"generated\":{}}},\"complete\":true,\"files\":[],\"duplications\":[],\"total\":{\"lines\":0,\"duplicatedLines\":0,\"duplicatedBlocks\":0,\"duplicatedFiles\":0,\"density\":0}}\n"
        );
    }

    #[test]
    fn nonempty_without_duplicates_has_zero_point_zero() {
        let report = guarded(Origin::File, vec![file(b"a.ts", b"")]).expect("звіт побудовано");
        assert_eq!(
            text(&report),
            "{\"sha\":null,\"source\":\"osavul\",\"methodologies\":[{\"id\":\"ts-duplication\",\"version\":3},{\"id\":\"rust-duplication\",\"version\":1}],\"scope\":{\"input\":\"file\",\"entries\":\"regular-files\",\"suffixes\":[\".ts\",\".tsx\",\".mts\",\".cts\",\".js\",\".jsx\",\".mjs\",\".cjs\",\".rs\"],\"skipped\":{\"unsupported\":{},\"generated\":{}}},\"complete\":true,\"files\":[{\"path\":\"a.ts\",\"lines\":1,\"duplicatedLines\":0,\"duplicatedBlocks\":0}],\"duplications\":[],\"total\":{\"lines\":1,\"duplicatedLines\":0,\"duplicatedBlocks\":0,\"duplicatedFiles\":0,\"density\":0.0}}\n"
        );
        let report = guarded(Origin::File, vec![file(b"a.ts", b"\n")]).expect("звіт побудовано");
        assert_eq!(json(&report)["files"][0]["lines"], 2);
    }

    #[test]
    fn short_file_prepares_successfully_and_unsupported_key_fails_per_file() {
        let analysis = analyze(&[file(b"a.ts", b"x\n"), file(b"b.py", b"x = 1\n")]);
        let c = analysis.files[0].as_ref().expect("короткий файл успішний");
        assert_eq!((c.duplicated_lines, c.duplicated_blocks), (0, 0));
        assert!(analysis.groups.is_empty());
        assert_eq!(analysis.files[1].as_ref().err(), Some(&"unsupported"));
    }

    // Виявляє зсув округлення густини: точна половина десятої має йти вгору, а не відкидатися.
    #[test]
    fn density_rounds_half_up_to_tenths() {
        assert_eq!(density_tenths(1, 16), 63);
        assert_eq!(density_tenths(0, 5), 0);
        assert_eq!(density_tenths(5, 5), 1000);
        assert_eq!(density_tenths(1, 3), 333);
        assert_eq!(density_tenths(1, 8), 125);
        // Точна половина десятої округлюється вгору: 1 із 2000 рядків — це 0.05 %, тобто 0.1.
        assert_eq!(density_tenths(1, 2000), 1);
    }

    #[test]
    fn density_formats_as_one_decimal_number() {
        let b = block("a");
        let src = format!("{b}{b}");
        let report =
            guarded(Origin::File, vec![file(b"a.ts", src.as_bytes())]).expect("звіт побудовано");
        // Блоки 1–10 та 11–20 суміжні, поза ними один порожній рядок.
        assert!(text(&report).ends_with("\"density\":95.2}}\n"));
        let src = format!("{b}x;\n{b}");
        let report =
            guarded(Origin::File, vec![file(b"a.ts", src.as_bytes())]).expect("звіт побудовано");
        assert!(text(&report).contains("\"lines\":22,"));
    }

    #[test]
    fn union_counts_overlaps_once() {
        assert_eq!(union_len(vec![(1, 10), (5, 14)]), 14);
        assert_eq!(union_len(vec![(1, 3), (4, 6)]), 6);
        assert_eq!(union_len(vec![(1, 10), (3, 4)]), 10);
        assert_eq!(union_len(vec![]), 0);
    }

    #[test]
    fn blocks_cover_comments_and_blank_lines_inside() {
        let a = "// x\n";
        let mut body = block("a");
        body = body.replacen('\n', "\n\n// inside\n", 1);
        let src = format!("{a}{body}k1 = 1;\n{}", block("a"));
        let report =
            guarded(Origin::File, vec![file(b"a.ts", src.as_bytes())]).expect("звіт побудовано");
        let v = json(&report);
        let blocks = &v["duplications"][0]["blocks"];
        assert_eq!(blocks[0]["startLine"], 2);
        assert_eq!(blocks[0]["endLine"], 13);
        assert_eq!(v["files"][0]["duplicatedBlocks"], 2);
        assert_eq!(v["files"][0]["duplicatedLines"], 12 + 10);
        assert_eq!(v["total"]["duplicatedFiles"], 1);
    }

    // Виявляє порушення порядку файлів, блоків і груп (шлях за байтами) та недетермінізм: два
    // побудови з однаковим входом мають дати однакові байти.
    #[test]
    fn files_blocks_and_groups_are_sorted_with_path_bytes() {
        let b = block("a");
        let other = block("z");
        let report = guarded(
            Origin::Commit("0123456789abcdef0123456789abcdef01234567"),
            vec![
                file(b"a.ts", b.as_bytes()),
                file(b"b.ts", other.as_bytes()),
                file(b"c.ts", other.as_bytes()),
                file(b"\xff.ts", b.as_bytes()),
            ],
        )
        .expect("звіт побудовано");
        let t = text(&report);
        assert!(t.starts_with("{\"sha\":\"0123456789abcdef0123456789abcdef01234567\",\"source\""));
        assert!(t.contains("\"files\":[{\"path\":\"a.ts\""));
        assert!(t.contains("{\"path\":null,\"pathBytes\":\"ff2e7473\",\"lines\":11"));
        assert!(t.contains(
            "\"duplications\":[{\"blocks\":[{\"path\":\"a.ts\",\"startLine\":1,\"endLine\":10},{\"path\":null,\"pathBytes\":\"ff2e7473\",\"startLine\":1,\"endLine\":10}]},{\"blocks\":[{\"path\":\"b.ts\""
        ));
        assert!(t.ends_with("}\n"));
        assert_eq!(t.matches('\n').count(), 1);
        let again = guarded(
            Origin::Commit("0123456789abcdef0123456789abcdef01234567"),
            vec![
                file(b"a.ts", b.as_bytes()),
                file(b"b.ts", other.as_bytes()),
                file(b"c.ts", other.as_bytes()),
                file(b"\xff.ts", b.as_bytes()),
            ],
        )
        .expect("звіт побудовано");
        assert_eq!(report.json, again.json);
    }

    // Виявляє втрату дублів зі справних файлів поруч із помилковими, хибний повний звіт та підміну
    // `null` у числах помилкового файла.
    #[test]
    fn errors_keep_nulls_next_to_valid_groups() {
        let b = block("a");
        let report = guarded(
            Origin::File,
            vec![
                file(b"a.ts", b.as_bytes()),
                file(b"b.ts", b.as_bytes()),
                file(b"bad.ts", b"let a = ;"),
                file(b"bin.ts", b"\xff"),
                FileInput {
                    path: b"gone.ts".to_vec(),
                    content: Err(ReadError),
                },
            ],
        )
        .expect("звіт побудовано");
        let v = json(&report);
        assert!(!report.complete);
        assert_eq!(v["complete"], false);
        assert!(v["total"].is_null());
        let analysis = analyze(&[
            file(b"a.ts", b.as_bytes()),
            file(b"b.ts", b.as_bytes()),
            file(b"bad.ts", b"let a = ;"),
            file(b"bin.ts", b"\xff"),
            FileInput {
                path: b"gone.ts".to_vec(),
                content: Err(ReadError),
            },
        ]);
        assert_eq!(analysis.duplicated_lines, 20);
        assert_eq!(analysis.groups.len(), 1);
        assert_eq!(analysis.groups[0].len(), 2);
        for i in [0, 1] {
            assert_eq!(analysis.files[i].as_ref().unwrap().duplicated_lines, 10);
        }
        let reasons: Vec<_> = analysis.files[2..]
            .iter()
            .map(|f| f.as_ref().err().copied())
            .collect();
        assert_eq!(
            reasons,
            [
                Some("syntax-error"),
                Some("invalid-utf8"),
                Some("read-error")
            ]
        );
        assert_eq!(v["duplications"].as_array().unwrap().len(), 1);
        assert_eq!(v["files"][0]["duplicatedLines"], 10);
        let t = text(&report);
        for (p, e) in [
            ("bad.ts", "syntax-error"),
            ("bin.ts", "invalid-utf8"),
            ("gone.ts", "read-error"),
        ] {
            assert!(t.contains(&format!(
                "{{\"path\":\"{p}\",\"lines\":null,\"duplicatedLines\":null,\"duplicatedBlocks\":null,\"error\":\"{e}\"}}"
            )));
        }
        assert!(t.contains("\"total\":null"));
    }

    #[test]
    fn all_files_failing_gives_incomplete_empty_report() {
        let report = guarded(Origin::File, vec![file(b"a.ts", b"\xff")]).expect("звіт побудовано");
        let v = json(&report);
        assert_eq!(v["complete"], false);
        assert_eq!(v["duplications"].as_array().unwrap().len(), 0);
        assert!(v["total"].is_null());
    }

    /// Rust-блок із 12 фізичних рядків; `tag` відрізняє блоки між собою.
    fn rust_block(tag: &str) -> String {
        let rows: String = (0..10)
            .map(|i| format!("let {tag}{i} = b{i} + c{i} + d{i} + e{i};\n"))
            .collect();
        format!("fn f() {{\n{rows}}}\n")
    }

    // Виявляє послідовне додавання груп за мовою замість спільного канонічного порядку, хибну
    // густину за одну мову та міжмовні групи.
    #[test]
    fn mixed_report_has_shared_order_and_density() {
        let ts = block("a");
        let rs = rust_block("a");
        let report = guarded(
            Origin::Directory,
            vec![
                file(b"a.rs", rs.as_bytes()),
                file(b"b.ts", ts.as_bytes()),
                file(b"c.ts", ts.as_bytes()),
                file(b"d.rs", rs.as_bytes()),
            ],
        )
        .expect("звіт побудовано");
        assert!(report.complete);
        let v = json(&report);
        let first: Vec<_> = v["duplications"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["blocks"][0]["path"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(first, ["a.rs", "b.ts"]);
        let t = &v["total"];
        assert_eq!(t["lines"], 13 + 11 + 11 + 13);
        assert_eq!(t["duplicatedLines"], 12 + 10 + 10 + 12);
        assert_eq!(t["duplicatedBlocks"], 4);
        assert_eq!(t["duplicatedFiles"], 4);
        assert_eq!(t["density"], 91.7);
        assert_eq!(
            v["methodologies"][1],
            serde_json::json!({"id": "rust-duplication", "version": 1})
        );
    }

    #[test]
    fn rust_failures_keep_groups_of_successful_files() {
        let rs = rust_block("a");
        let wide = format!("fn f(){{ let a = [{}]; }}", "0,".repeat(400));
        let report = guarded(
            Origin::Directory,
            vec![
                file(b"a.rs", rs.as_bytes()),
                file(b"b.rs", rs.as_bytes()),
                file(b"bad.rs", b"fn ("),
                file(b"bin.rs", b"\xff"),
                file(b"deep.rs", wide.as_bytes()),
                FileInput {
                    path: b"gone.rs".to_vec(),
                    content: Err(ReadError),
                },
            ],
        )
        .expect("звіт побудовано");
        let v = json(&report);
        assert!(!report.complete);
        assert!(v["total"].is_null());
        assert_eq!(v["duplications"].as_array().unwrap().len(), 1);
        let reasons: Vec<_> = v["files"].as_array().unwrap()[2..]
            .iter()
            .map(|f| (f["error"].as_str().unwrap(), f["lines"].is_null()))
            .collect();
        assert_eq!(
            reasons,
            [
                ("syntax-error", true),
                ("invalid-utf8", true),
                ("nesting-limit", true),
                ("read-error", true)
            ]
        );
        assert_eq!(v["files"][0]["duplicatedLines"], 12);
    }

    #[test]
    fn corpus_matches_expected_tsv() {
        check_corpus("ts-duplication", 16);
        check_corpus("rust-duplication", 70);
    }

    /// Операції корпусу над входом `input`: `replace:шлях:було:стало`; `line:шлях:N:текст` (рядок N
    /// з одиниці; `\n` у тексті — LF); `cr:шлях:N` (LF наприкінці рядка N замінюється одиноким
    /// CR); `bom:шлях`, `crlf:шлях`, `shebang:шлях`. Операції інших шляхів пропускаються.
    fn apply_variant(name: &str, input: &str, op: &str, bytes: Vec<u8>) -> Vec<u8> {
        let parts: Vec<&str> = op.splitn(4, ':').collect();
        if parts.get(1) != Some(&input) {
            return bytes;
        }
        let text = String::from_utf8(bytes).unwrap();
        let lines = |n: &str| n.parse::<usize>().unwrap() - 1;
        let text = match parts[0] {
            "replace" => {
                assert!(text.contains(parts[2]), "{name}: variant {op}");
                text.replace(parts[2], parts[3])
            }
            "line" => {
                let mut rows: Vec<String> = text.split('\n').map(str::to_string).collect();
                rows[lines(parts[2])] = parts[3].replace("\\n", "\n");
                rows.join("\n")
            }
            "cr" => {
                let at = text
                    .match_indices('\n')
                    .nth(lines(parts[2]))
                    .map(|(i, _)| i)
                    .unwrap();
                format!("{}\r{}", &text[..at], &text[at + 1..])
            }
            "bom" => format!("\u{feff}{text}"),
            "crlf" => text.replace('\n', "\r\n"),
            "shebang" => format!("#!/usr/bin/env x\n{text}"),
            _ => panic!("{name}: невідома операція {op}"),
        };
        text.into_bytes()
    }

    fn check_corpus(name: &str, expected_rows: usize) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        let table = std::fs::read_to_string(dir.join("expected.tsv")).unwrap();
        let mut rows = 0;
        for line in table.lines().skip(1) {
            let cols: Vec<&str> = line.split('\t').collect();
            let name = cols[0];
            // Необов'язковий сьомий стовпець: операції над входами в пам'яті, через `¦`.
            let ops: Vec<&str> = cols.get(6).map_or(Vec::new(), |v| {
                v.split('¦').filter(|op| !op.is_empty()).collect()
            });
            let inputs: Vec<FileInput> = cols[2]
                .split(',')
                .map(|p| {
                    let mut bytes = std::fs::read(dir.join(p)).unwrap();
                    for op in &ops {
                        bytes = apply_variant(name, p, op, bytes);
                    }
                    file(p.as_bytes(), &bytes)
                })
                .collect();
            let report = guarded(Origin::Directory, inputs).expect("звіт побудовано");
            let v = json(&report);
            assert_eq!(v["complete"], true, "{name}");

            let groups: Vec<String> = v["duplications"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| {
                    g["blocks"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|b| {
                            format!(
                                "{}:{}-{}",
                                b["path"].as_str().unwrap(),
                                b["startLine"],
                                b["endLine"]
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            let groups = if groups.is_empty() {
                "-".to_string()
            } else {
                groups.join(";")
            };
            assert_eq!(groups, cols[3], "{name}: groups");

            let files: Vec<String> = v["files"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| {
                    format!(
                        "{}:{}:{}:{}",
                        f["path"].as_str().unwrap(),
                        f["lines"],
                        f["duplicatedLines"],
                        f["duplicatedBlocks"]
                    )
                })
                .collect();
            assert_eq!(files.join(" "), cols[4], "{name}: files");

            let t = &v["total"];
            let total = format!(
                "{}:{}:{}:{}:{}",
                t["lines"],
                t["duplicatedLines"],
                t["duplicatedBlocks"],
                t["duplicatedFiles"],
                t["density"]
            );
            assert_eq!(total, cols[5], "{name}: total");
            rows += 1;
        }
        assert_eq!(rows, expected_rows);
    }
}
