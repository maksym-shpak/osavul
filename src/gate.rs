//! Quality gate: порівнює суми правил `check` і `duplicatedLines` двох комітів та будує текстовий
//! вердикт із місцями порушень. Аналіз виконують рушій правил і модуль дублювання; тут лише
//! порівняння, відбір подробиць і формат виводу.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::check::{self, Finding, Rule};
use crate::complexity_report::FileInput;
use crate::duplication_report::{self, Analysis};
use crate::git_tree;
use crate::local_tree;

/// Готовий результат порівняння: повний stdout, код 0, 1 або 3 і попередження про файли бази.
pub struct Verdict {
    pub stdout: Vec<u8>,
    pub code: u8,
    pub warnings: Vec<String>,
}

struct Found {
    key: Vec<u8>,
    rule: &'static Rule,
    line: usize,
}

struct Side {
    /// Дослівний аргумент теки для подання шляхів у формі `--path`.
    prefix: Option<Vec<u8>>,
    findings: Vec<Found>,
    dup_keys: Vec<Vec<u8>>,
    dup: Analysis,
    /// Є код у вибірках умов (до відсікання за підтримкою).
    has_code: bool,
    /// Хоча б один файл успішно оброблено хоча б однією умовою.
    measured: bool,
}

struct Raw {
    label: &'static str,
    keys: Vec<Vec<u8>>,
    selections: Vec<git_tree::Selection>,
    contents: Vec<Result<Vec<u8>, String>>,
    prefix: Option<Vec<u8>>,
    counts: git_tree::CodeCounts,
}

impl Raw {
    fn needs_rust(&self) -> bool {
        // Рішення залежить лише від відібраних ключів, а не від того, чи вдалося їх прочитати.
        self.keys
            .iter()
            .zip(&self.selections)
            .any(|(k, s)| s.check && check::uses_rust(k))
    }
}

/// Порівнює два коміти. `Err` — фатальна відмова: кожен елемент є рядком діагностики
/// (попередження бази, якщо вони вже встановлені, ідуть першими).
pub fn compare_commits(base: &str, rev: &str) -> Result<Verdict, Vec<String>> {
    compare(collect("база", base), collect("ревізія", rev))
}

/// Порівнює коміт бази з поточним вмістом теки `dir` (верхня тека робочого дерева).
pub fn compare_worktree(base: &str, dir: &std::ffi::OsStr) -> Result<Verdict, Vec<String>> {
    compare(collect("база", base), collect_worktree(dir))
}

fn compare(
    base_raw: Result<Raw, String>,
    target_raw: Result<Raw, String>,
) -> Result<Verdict, Vec<String>> {
    let (base_raw, target_raw) = match (base_raw, target_raw) {
        (Ok(b), Ok(t)) => (b, t),
        (b, t) => {
            // Уже встановлені пофайлові діагностики доступного боку не втрачаємо.
            let (mut warnings, mut file_errors, mut errors) = (Vec::new(), Vec::new(), Vec::new());
            let mut skips = Vec::new();
            for side in [b, t] {
                match side {
                    Ok(raw) => {
                        analyze(&raw, true, &mut warnings, &mut file_errors);
                        skips.extend(skipped_lines(&raw));
                    }
                    Err(e) => errors.push(e),
                }
            }
            warnings.extend(skips);
            warnings.extend(errors);
            warnings.extend(file_errors);
            return Err(warnings);
        }
    };

    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    // Єдиний `.rs` у базі може не дійти до rustc (не читається чи не декодується), тому
    // працездатність потрібного режиму перевіряється окремо, на коректному тексті.
    let rust_ok = if base_raw.needs_rust() || target_raw.needs_rust() {
        match check::probe_rust() {
            Ok(()) => true,
            Err(e) => {
                errors.push(e.reason);
                false
            }
        }
    } else {
        true
    };
    let base_side = analyze(&base_raw, rust_ok, &mut warnings, &mut errors);
    let target_side = analyze(&target_raw, rust_ok, &mut warnings, &mut errors);
    if !errors.is_empty() {
        let mut lines = warnings;
        for raw in [&base_raw, &target_raw] {
            lines.extend(skipped_lines(raw));
        }
        lines.extend(errors);
        return Err(lines);
    }
    // Код без жодного успішного виміру цілі: порівняння сум було б хибним успіхом.
    let mut verdict = if target_side.has_code && !target_side.measured {
        Verdict {
            stdout: "gate: нічого не виміряно\n".as_bytes().to_vec(),
            code: 3,
            warnings: Vec::new(),
        }
    } else {
        render_verdict(&base_side, &target_side)
    };
    for raw in [&base_raw, &target_raw] {
        warnings.extend(skipped_lines(raw));
    }
    verdict.warnings = warnings;
    Ok(verdict)
}

fn collect(label: &'static str, rev: &str) -> Result<Raw, String> {
    let inv = git_tree::gate_inventory(rev).map_err(|e| format!("{label}: {e}"))?;
    let contents = git_tree::read_contents(&inv.entries)
        .into_iter()
        .map(|r| r.map_err(|e| e.reason().to_string()))
        .collect();
    Ok(exclude_generated(Raw {
        label,
        keys: inv.entries.into_iter().map(|e| e.path).collect(),
        selections: inv.selections,
        contents,
        prefix: None,
        counts: inv.counts,
    }))
}

fn collect_worktree(dir: &std::ffi::OsStr) -> Result<Raw, String> {
    let inv = git_tree::worktree_inventory(std::path::Path::new(dir))
        .map_err(|e| format!("ревізія: {e}"))?;
    let contents = inv
        .keys
        .iter()
        .map(|k| local_tree::read_key(&inv.root, k))
        .collect();
    Ok(exclude_generated(Raw {
        label: "ревізія",
        keys: inv.keys,
        selections: inv.selections,
        contents,
        counts: inv.counts,
        prefix: Some(local_tree::os_bytes(dir)),
    }))
}

/// Відсікає виключені за вмістом файли до запуску умов. Файл рахується в кожній умові, вибірка якої
/// його містила; помилки читання лишаються при своїх ключах.
fn exclude_generated(raw: Raw) -> Raw {
    let Raw {
        label,
        keys,
        selections,
        contents,
        prefix,
        mut counts,
    } = raw;
    let (mut kept_keys, mut kept_selections, mut kept_contents) =
        (Vec::new(), Vec::new(), Vec::new());
    for ((key, selection), content) in keys.into_iter().zip(selections).zip(contents) {
        let suffix = crate::source_kind::code_suffix(&key);
        match (&content, suffix) {
            (Ok(bytes), Some(suffix)) if crate::generated::classify(&key, bytes).is_some() => {
                counts.record_generated(selection, suffix);
            }
            _ => {
                kept_keys.push(key);
                kept_selections.push(selection);
                kept_contents.push(content);
            }
        }
    }
    Raw {
        label,
        keys: kept_keys,
        selections: kept_selections,
        contents: kept_contents,
        prefix,
        counts,
    }
}

/// Ненульові зведення пропусків боку: умови в порядку вердикту (правила за ідентифікатором, потім
/// `duplication`), суфікси в байтовому порядку.
fn skipped_lines(raw: &Raw) -> Vec<String> {
    let side = if raw.label == "база" {
        "база"
    } else {
        "ціль"
    };
    // Усередині умови спершу непідтримуваний код, потім виключений.
    let line = |condition: &str, skips: &local_tree::Skips| {
        let unsupported = (!skips.unsupported.is_empty()).then(|| {
            format!(
                "{side}: {condition}: пропущено файлів коду без підтримки: {}",
                local_tree::skipped_pairs(&skips.unsupported)
            )
        });
        let generated = (!skips.generated.is_empty()).then(|| {
            format!(
                "{side}: {condition}: пропущено згенерованих і мініфікованих файлів: {}",
                local_tree::skipped_pairs(&skips.generated)
            )
        });
        [unsupported, generated]
    };
    let mut ids: Vec<&str> = check::rules().iter().map(|r| r.id).collect();
    ids.sort();
    let mut lines: Vec<String> = ids
        .into_iter()
        .flat_map(|id| line(id, &raw.counts.check))
        .flatten()
        .collect();
    lines.extend(line("duplication", &raw.counts.dup).into_iter().flatten());
    lines
}

struct Failure {
    tool: bool,
    reason: String,
}

fn analyze(raw: &Raw, rust_ok: bool, warnings: &mut Vec<String>, errors: &mut Vec<String>) -> Side {
    let is_base = raw.label == "база";
    // Один файл дає один запис незалежно від того, скільки умов його відхилили.
    let mut failures: BTreeMap<Vec<u8>, Failure> = BTreeMap::new();
    let mut fail = |key: &Vec<u8>, tool: bool, reason: String| {
        let slot = failures.entry(key.clone());
        match slot {
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(Failure { tool, reason });
            }
            std::collections::btree_map::Entry::Occupied(mut o) => {
                if tool && !o.get().tool {
                    o.insert(Failure { tool, reason });
                }
            }
        }
    };
    let mut findings = Vec::new();
    let mut measured = false;
    let mut dup_keys = Vec::new();
    let mut dup_inputs = Vec::new();
    let rows = raw.keys.iter().zip(&raw.selections);
    for ((key, selection), content) in rows.zip(&raw.contents) {
        // Для бази достатньо байтового ключа: неподатний шлях не заважає підрахунку.
        if !is_base && let Err(reason) = print_path(raw.prefix.as_deref(), key) {
            fail(key, false, reason);
        }
        if selection.check {
            match content {
                // Без rustc синтаксис не перевірити, але кодування файла від нього не залежить.
                Ok(bytes) if !rust_ok && check::uses_rust(key) => {
                    if let Err(e) = std::str::from_utf8(bytes) {
                        fail(key, false, format!("вміст не є UTF-8: {e}"));
                    }
                }
                Ok(bytes) => match check::check_bytes(key, bytes) {
                    Ok(checked) => {
                        measured |= checked.measured;
                        findings.extend(checked.positions.into_iter().map(|(rule, line)| Found {
                            key: key.clone(),
                            rule,
                            line,
                        }))
                    }
                    Err(e) => fail(key, e.kind == check::FailureKind::Tool, e.reason),
                },
                Err(reason) => fail(key, false, reason.clone()),
            }
        }
        if selection.dup {
            dup_keys.push(key.clone());
            dup_inputs.push(FileInput {
                path: key.clone(),
                content: match content {
                    Ok(b) => Ok(b.clone()),
                    Err(_) => Err(git_tree::ReadError),
                },
            });
        }
    }
    let dup = match duplication_report::analyze_guarded(&dup_inputs) {
        Ok(dup) => dup,
        Err(e) => {
            // Збій потоку стосується всього боку: пофайлових записів він не породжує.
            errors.push(format!("{}: {e}", raw.label));
            Analysis::empty()
        }
    };
    for (key, outcome) in dup_keys.iter().zip(&dup.files) {
        match outcome {
            Ok(_) => measured = true,
            Err(reason) => fail(key, false, (*reason).to_string()),
        }
    }
    for (key, f) in failures {
        let name = check::shown(&key);
        if is_base && !f.tool {
            warnings.push(format!(
                "попередження: {}: {name}: {} (файл бази: його внесок рахується за тим, що вдалося визначити)",
                raw.label, f.reason
            ));
        } else {
            errors.push(format!("{}: {name}: {}", raw.label, f.reason));
        }
    }
    Side {
        prefix: raw.prefix.clone(),
        findings,
        dup_keys,
        dup,
        has_code: raw.counts.has_code,
        measured,
    }
}

fn print_path(prefix: Option<&[u8]>, key: &[u8]) -> Result<Vec<u8>, String> {
    match prefix {
        None => check::commit_path(key),
        Some(arg) => check::directory_path(arg, key),
    }
}

impl Side {
    /// Подання шляху для виводу; шляхи цілі вже перевірено в `analyze`.
    fn shown(&self, key: &[u8]) -> Vec<u8> {
        print_path(self.prefix.as_deref(), key).unwrap_or_else(|_| key.to_vec())
    }
}

fn state(violated: bool) -> &'static str {
    if violated {
        "не пройдено"
    } else {
        "пройдено"
    }
}

fn render_verdict(base: &Side, target: &Side) -> Verdict {
    let mut out = Vec::new();
    let mut failed = false;

    let mut rules: Vec<&'static Rule> = check::rules().to_vec();
    rules.sort_by_key(|r| r.id);
    for rule in rules {
        let count = |side: &Side| {
            side.findings
                .iter()
                .filter(|f| f.rule.id == rule.id)
                .count()
        };
        let (was, now) = (count(base), count(target));
        let violated = now > was;
        failed |= violated;
        out.extend_from_slice(
            format!(
                "{}: {}: було {was}, стало {now}\n",
                rule.id,
                state(violated)
            )
            .as_bytes(),
        );
        if violated {
            out.extend(rule_details(rule, base, target));
        }
    }

    let (was, now) = (base.dup.duplicated_lines, target.dup.duplicated_lines);
    let violated = now > was;
    failed |= violated;
    out.extend_from_slice(
        format!(
            "duplication: {}: було {was}, стало {now}\n",
            state(violated)
        )
        .as_bytes(),
    );
    if violated {
        out.extend(duplication_details(base, target));
    }

    out.extend_from_slice(format!("gate: {}\n", state(failed)).as_bytes());
    Verdict {
        stdout: out,
        code: u8::from(failed),
        warnings: Vec::new(),
    }
}

/// Усі знахідки правила в цілі з тих файлів, де їх побільшало проти того самого ключа в базі.
fn rule_details(rule: &Rule, base: &Side, target: &Side) -> Vec<u8> {
    fn per_key<'a>(side: &'a Side, id: &str) -> HashMap<&'a [u8], usize> {
        let mut map: HashMap<&[u8], usize> = HashMap::new();
        for f in side.findings.iter().filter(|f| f.rule.id == id) {
            *map.entry(f.key.as_slice()).or_default() += 1;
        }
        map
    }
    let (was, now) = (per_key(base, rule.id), per_key(target, rule.id));
    let mut shown: Vec<Finding> = target
        .findings
        .iter()
        .filter(|f| f.rule.id == rule.id)
        .filter(|f| now[f.key.as_slice()] > was.get(f.key.as_slice()).copied().unwrap_or(0))
        .map(|f| Finding {
            path: target.shown(&f.key),
            line: f.line,
            rule: f.rule.id,
            message: f.rule.message,
        })
        .collect();
    check::render(&mut shown)
}

/// Кожна група цілі, що має входження у файлі зі зростанням `duplicatedLines`, з усіма
/// входженнями. Номери йдуть поспіль лише за показаними групами.
fn duplication_details(base: &Side, target: &Side) -> Vec<u8> {
    let was: HashMap<&[u8], u64> = base
        .dup_keys
        .iter()
        .zip(&base.dup.files)
        .filter_map(|(k, c)| c.as_ref().ok().map(|c| (k.as_slice(), c.duplicated_lines)))
        .collect();
    let grown: HashSet<usize> = target
        .dup
        .files
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let now = c.as_ref().ok()?.duplicated_lines;
            let before = was.get(target.dup_keys[i].as_slice()).copied().unwrap_or(0);
            (now > before).then_some(i)
        })
        .collect();
    let mut out = Vec::new();
    let mut number = 0;
    for group in &target.dup.groups {
        if !group.iter().any(|(file, _, _)| grown.contains(file)) {
            continue;
        }
        number += 1;
        for &(file, start, end) in group {
            out.extend_from_slice(&target.shown(&target.dup_keys[file]));
            out.extend_from_slice(
                format!(":{start}-{end}: duplication: група {number}\n").as_bytes(),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(check: bool, dup: bool) -> git_tree::Selection {
        git_tree::Selection { check, dup }
    }

    // Виявляє втрату виключених за вмістом файлів у вибірках умов і подвійний облік: кожен файл
    // рахується лише в умовах, що його містили, а помилка читання лишається при ключі.
    #[test]
    fn content_exclusion_removes_inputs_and_counts_per_condition() {
        let raw = Raw {
            label: "ціль",
            keys: vec![
                b"a.js".to_vec(),
                b"b.js".to_vec(),
                b"c.js".to_vec(),
                b"d.ts".to_vec(),
            ],
            selections: vec![
                sel(true, true),
                sel(false, true),
                sel(true, true),
                sel(true, true),
            ],
            contents: vec![
                Ok(b"// @generated\n".to_vec()),
                Ok(b"/* @generated */".to_vec()),
                Err("read-error".to_string()),
                Ok(b"// @generated\n".to_vec()),
            ],
            prefix: None,
            counts: git_tree::CodeCounts {
                has_code: true,
                ..Default::default()
            },
        };
        let raw = exclude_generated(raw);
        assert_eq!(raw.keys, [b"c.js".to_vec(), b"d.ts".to_vec()]);
        assert_eq!(raw.selections.len(), 2);
        assert_eq!(raw.contents.len(), 2);
        assert_eq!(
            raw.counts.check.generated.into_iter().collect::<Vec<_>>(),
            [(".js", 1)]
        );
        assert_eq!(
            raw.counts.dup.generated.into_iter().collect::<Vec<_>>(),
            [(".js", 2)]
        );
    }

    #[test]
    fn summaries_list_unsupported_before_generated_within_each_condition() {
        let mut counts = git_tree::CodeCounts::default();
        counts.check.unsupported.insert(".py", 1);
        counts.dup.unsupported.insert(".py", 2);
        counts.record_generated(sel(true, true), ".js");
        let raw = Raw {
            label: "база",
            keys: vec![],
            selections: vec![],
            contents: vec![],
            prefix: None,
            counts,
        };
        let lines = skipped_lines(&raw);
        let n = check::rules().len();
        assert_eq!(lines.len(), 2 * n + 2);
        assert!(lines[0].ends_with("без підтримки: .py 1"));
        assert!(lines[1].ends_with("згенерованих і мініфікованих файлів: .js 1"));
        assert_eq!(
            lines[2 * n],
            "база: duplication: пропущено файлів коду без підтримки: .py 2"
        );
        assert_eq!(
            lines[2 * n + 1],
            "база: duplication: пропущено згенерованих і мініфікованих файлів: .js 1"
        );
    }
}
