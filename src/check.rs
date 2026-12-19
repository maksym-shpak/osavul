//! Рушій `osavul check`: інвентар файлів, мова за суфіксом, запуск застосовних правил, сортування,
//! вивід і код завершення. Що саме є знахідкою, вирішують правила; рушій знає лише позиції.

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use crate::empty_test::EMPTY_TEST;
use crate::local_tree::{self, InputKind};

pub use crate::source_kind::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    File,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectError {
    pub kind: FailureKind,
    pub reason: String,
}

impl DetectError {
    pub fn file(reason: impl Into<String>) -> Self {
        Self {
            kind: FailureKind::File,
            reason: reason.into(),
        }
    }

    pub fn tool(reason: impl Into<String>) -> Self {
        Self {
            kind: FailureKind::Tool,
            reason: reason.into(),
        }
    }
}

impl std::fmt::Display for DetectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

/// Мовна реалізація: вміст одного файла й байтовий ключ для режиму розбору → фізичні рядки від 1 (з
/// повторами) або причина відмови з категорією.
pub type Detector = fn(&[u8], &[u8]) -> Result<Vec<usize>, DetectError>;

/// Правило: один ідентифікатор і повідомлення для всіх мов та реалізація для кожної мови.
pub struct Rule {
    pub id: &'static str,
    pub message: &'static str,
    pub detectors: &'static [(Lang, Detector)],
}

const RULES: &[&Rule] = &[&EMPTY_TEST];

/// Повний реєстр правил: кожне з них стає окремою умовою gate.
pub fn rules() -> &'static [&'static Rule] {
    RULES
}

/// Чи застосовується до ключа Rust-реалізація правил, тобто потрібен локальний `rustc`.
pub fn uses_rust(key: &[u8]) -> bool {
    language_of(key) == Some(Lang::Rust)
}

/// Перевіряє, що `rustc` у потрібному синтаксичному режимі працює на коректному тексті. Будь-яка
/// відмова тут — недоступність інструмента, а не помилка чийогось файла.
pub fn probe_rust() -> Result<(), DetectError> {
    crate::empty_rust_test::probe().map_err(|e| DetectError::tool(e.reason))
}

/// Шлях знахідки для коміту: кореневий ключ без префікса; має вміщуватися в один запис.
pub fn commit_path(key: &[u8]) -> Result<Vec<u8>, String> {
    if key.contains(&b'\n') {
        return Err("шлях містить перенесення рядка й не вміщується в один запис".into());
    }
    Ok(key.to_vec())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub path: Vec<u8>,
    pub line: usize,
    pub rule: &'static str,
    pub message: &'static str,
}

/// Мова ключа, якщо хоча б одне правило має для неї детектор.
fn language_of(key: &[u8]) -> Option<Lang> {
    let lang = crate::source_kind::connected_language_of(key)?;
    RULES
        .iter()
        .any(|r| r.detectors.iter().any(|(l, _)| *l == lang))
        .then_some(lang)
}

/// Сортує за байтами шляху, номером рядка й ідентифікатором правила та формує текст звіту.
/// Повтори зберігаються.
pub fn render(findings: &mut [Finding]) -> Vec<u8> {
    findings.sort_by(|a, b| (&a.path, a.line, a.rule).cmp(&(&b.path, b.line, b.rule)));
    let mut out = Vec::new();
    for f in findings.iter() {
        out.extend_from_slice(&f.path);
        out.extend_from_slice(format!(":{}: {}: {}\n", f.line, f.rule, f.message).as_bytes());
    }
    out
}

/// Шлях знахідки в теці `arg`, як у `check` для теки.
pub fn directory_path(arg: &[u8], key: &[u8]) -> Result<Vec<u8>, String> {
    printed_path(arg, InputKind::Directory, key)
}

/// Шлях знахідки: для явного файла — дослівний аргумент, для теки — аргумент, `/` (якщо аргумент
/// ще не закінчується роздільником) і ключ файла.
fn printed_path(arg: &[u8], kind: InputKind, key: &[u8]) -> Result<Vec<u8>, String> {
    let mut path = arg.to_vec();
    if kind == InputKind::Directory {
        let sep_native = cfg!(windows) && path.last() == Some(&b'\\');
        if path.last() != Some(&b'/') && !sep_native {
            // «C:» + «/x» змінило б адресу з відносної в діску на кореневу.
            if cfg!(windows) && path.last() == Some(&b':') {
                return Err(
                    "корінь із завершальним `:` не можна поєднати з відносним ключем".into(),
                );
            }
            path.push(b'/');
        }
        if cfg!(windows) && key.contains(&0xEF) && String::from_utf8_lossy(key).contains('\u{fffd}')
        {
            return Err("ім'я файла не має точного UTF-8 подання".into());
        }
        path.extend_from_slice(key);
    }
    if path.contains(&b'\n') {
        return Err("шлях містить перенесення рядка й не вміщується в один запис".into());
    }
    Ok(path)
}

pub fn shown(path: &[u8]) -> String {
    let s = String::from_utf8_lossy(path);
    if s.contains('\n') || s.contains('\u{fffd}') {
        format!("{s:?}")
    } else {
        s.into_owned()
    }
}

/// Виконує перевірку й повертає код завершення; stdout і stderr передаються окремо для тестів.
pub fn execute(arg: &OsStr, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8 {
    let arg_bytes = local_tree::os_bytes(arg);
    let local_tree::Selection {
        kind,
        selected,
        mut skips,
    } = match local_tree::select(Path::new(arg), &local_tree::CHECK) {
        Ok(v) => v,
        Err(reason) => {
            let _ = writeln!(stderr, "osavul: {reason}");
            return 2;
        }
    };
    let mut findings = Vec::new();
    let mut failed = false;
    for file in &selected {
        let label = printed_path(&arg_bytes, kind, &file.key);
        // Коли шлях знахідки неподатний, діагностика все одно називає файл: аргумент + ключ.
        let name = match &label {
            Ok(path) => shown(path),
            Err(_) => {
                let mut raw = arg_bytes.clone();
                if kind == InputKind::Directory {
                    raw.push(b'/');
                    raw.extend_from_slice(&file.key);
                }
                format!("{:?}", String::from_utf8_lossy(&raw))
            }
        };
        let result = check_file(&file.disk, &file.key);
        let positions = match result {
            Ok(Read::Generated(reason)) => {
                if kind == InputKind::File {
                    // Явно запитаний файл мусить мати вимір або зрозумілу відмову.
                    let _ = writeln!(
                        stderr,
                        "osavul: {}",
                        local_tree::explicit_generated_error(&name, &file.key, reason)
                    );
                    return 2;
                }
                skips.add_generated(&file.key);
                continue;
            }
            Ok(Read::Checked(checked)) => checked.positions,
            Err(reason) => {
                failed = true;
                let _ = writeln!(stderr, "osavul: {name}: {reason}");
                continue;
            }
        };
        if positions.is_empty() {
            continue;
        }
        match label {
            Ok(path) => findings.extend(positions.into_iter().map(|(rule, line)| Finding {
                path: path.clone(),
                line,
                rule: rule.id,
                message: rule.message,
            })),
            Err(reason) => {
                failed = true;
                let _ = writeln!(stderr, "osavul: {name}: {reason}");
            }
        }
    }
    if !skips.unsupported.is_empty()
        && writeln!(
            stderr,
            "osavul: пропущено файлів коду без підтримки: {}",
            local_tree::skipped_pairs(&skips.unsupported)
        )
        .is_err()
    {
        failed = true;
    }
    if !skips.generated.is_empty()
        && writeln!(
            stderr,
            "osavul: пропущено згенерованих і мініфікованих файлів: {}",
            local_tree::skipped_pairs(&skips.generated)
        )
        .is_err()
    {
        failed = true;
    }
    let report = render(&mut findings);
    if let Err(e) = stdout.write_all(&report).and_then(|()| stdout.flush()) {
        let _ = writeln!(stderr, "osavul: не вдалося записати звіт: {e}");
        return 2;
    }
    if failed {
        2
    } else {
        u8::from(!findings.is_empty())
    }
}

enum Read {
    Checked(Checked),
    /// Файл виключено за вмістом: детектори не запускаються.
    Generated(crate::generated::Reason),
}

/// Читає файл і запускає всі застосовні правила; успіх лише коли успішні всі.
fn check_file(disk: &Path, key: &[u8]) -> Result<Read, DetectError> {
    let source =
        std::fs::read(disk).map_err(|e| DetectError::file(format!("не вдалося прочитати: {e}")))?;
    if let Some(reason) = crate::generated::classify(key, &source) {
        return Ok(Read::Generated(reason));
    }
    check_bytes(key, &source).map(Read::Checked)
}

pub struct Checked {
    pub positions: Vec<(&'static Rule, usize)>,
    /// Застосовний детектор справді виконався успішно; порожні `positions` самі цього не кажуть.
    pub measured: bool,
}

/// Застосовує правила до вже прочитаних байтів; `key` визначає мову й режим розбору.
pub fn check_bytes(key: &[u8], source: &[u8]) -> Result<Checked, DetectError> {
    let Some(lang) = language_of(key) else {
        return Ok(Checked {
            positions: Vec::new(),
            measured: false,
        });
    };
    let mut all = Vec::new();
    for rule in RULES {
        for (l, detect) in rule.detectors {
            if *l == lang {
                for line in detect(source, key)? {
                    all.push((*rule, line));
                }
            }
        }
    }
    Ok(Checked {
        positions: all,
        measured: true,
    })
}

pub fn run(arg: &OsStr) -> ExitCode {
    ExitCode::from(execute(
        arg,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(path: &str, line: usize, rule: &'static str) -> Finding {
        Finding {
            path: path.as_bytes().to_vec(),
            line,
            rule,
            message: "m",
        }
    }

    #[test]
    fn orders_by_path_bytes_numeric_line_rule_and_keeps_duplicates() {
        let mut v = vec![
            f("b", 1, "a-rule"),
            f("a/x", 2, "z-rule"),
            f("a", 10, "a-rule"),
            f("a", 9, "z-rule"),
            f("a", 9, "a-rule"),
            f("a", 9, "a-rule"),
        ];
        let text = String::from_utf8(render(&mut v)).unwrap();
        assert_eq!(
            text,
            "a:9: a-rule: m\na:9: a-rule: m\na:9: z-rule: m\na:10: a-rule: m\na/x:2: z-rule: m\nb:1: a-rule: m\n"
        );
    }

    #[test]
    fn printed_path_joins_directory_without_doubling_separator() {
        let p = |a: &str, k: &str, kind| printed_path(a.as_bytes(), kind, k.as_bytes()).unwrap();
        assert_eq!(p("./src", "a/b.rs", InputKind::Directory), b"./src/a/b.rs");
        assert_eq!(p("./src/", "a.rs", InputKind::Directory), b"./src/a.rs");
        assert_eq!(p("./x.rs", "x.rs", InputKind::File), b"./x.rs");
        assert_eq!(p(".", "a.rs", InputKind::Directory), b"./a.rs");
        assert!(printed_path(b"d", InputKind::Directory, b"a\nb.rs").is_err());
        assert!(printed_path(b"a\nb.rs", InputKind::File, b"b.rs").is_err());
    }
}
