//! Інвентар і вміст `.ts`-файлів зафіксованого коміту через локальний Git.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

use crate::local_tree;

/// Вміст об'єкта не вдалося отримати: його немає, він не `blob` або вивід Git обірвано.
#[derive(Debug, PartialEq, Eq)]
pub struct ReadError;

impl ReadError {
    /// Стабільна причина для звіту.
    pub fn reason(&self) -> &'static str {
        "read-error"
    }
}

#[derive(Debug)]
pub struct Entry {
    /// Вихідні байти шляху від кореня Git-дерева.
    pub path: Vec<u8>,
    /// Ідентифікатор `blob`, за яким читається вміст.
    pub oid: String,
}

#[derive(Debug)]
pub struct Inventory {
    /// Повний SHA коміту, до якого розв'язано ревізію.
    pub sha: String,
    /// Упорядковано за байтами шляху.
    pub entries: Vec<Entry>,
    /// Пропуски за записами дерева: непідтримуваний код і виключені за іменем файли (без читання).
    /// Виключення за вмістом додається після читання.
    pub skips: local_tree::Skips,
}

pub fn git() -> Command {
    let mut cmd = Command::new("git");
    // Підміна об'єктів (refs/replace) не повинна змінювати виміряний коміт.
    cmd.arg("--no-replace-objects")
        .env("GIT_NO_REPLACE_OBJECTS", "1");
    // У частковому клоні відсутній об'єкт має бути помилкою читання, а не мережевим довантаженням.
    cmd.env("GIT_NO_LAZY_FETCH", "1");
    cmd
}

/// Виконує команду Git без `stdin` і повертає `stdout`; при невдачі помилка містить `stderr` із
/// префіксом `what`.
fn run(mut cmd: Command, what: &str) -> Result<Vec<u8>, String> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("не вдалося запустити git: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        let msg = String::from_utf8_lossy(&out.stderr);
        Err(format!("{what}: {}", msg.trim()))
    }
}

/// Абсолютна база зіставлення зовнішніх звітів: верхня тека робочого дерева, а для bare — тека
/// самого репозиторію. Байти імені зберігаються, знімається лише службовий LF.
pub fn match_root() -> Result<Vec<u8>, String> {
    let mut cmd = git();
    cmd.args(["rev-parse", "--is-bare-repository"]);
    let bare = run(cmd, "не вдалося визначити тип репозиторію")?;
    let mut cmd = git();
    if bare.trim_ascii() == b"true" {
        cmd.args(["rev-parse", "--absolute-git-dir"]);
    } else {
        cmd.args(["rev-parse", "--show-toplevel"]);
    }
    let mut out = run(cmd, "не вдалося визначити корінь репозиторію")?;
    if out.last() == Some(&b'\n') {
        out.pop();
    }
    if out.is_empty() {
        return Err("не вдалося визначити корінь репозиторію: порожня відповідь".to_string());
    }
    Ok(out)
}

/// Розв'язує ревізію до повного SHA коміту й повертає впорядкований інвентар звичайних файлів із
/// суфіксами політики від кореня дерева цього коміту. Ключі з `not_counted` не додаються до
/// кількостей пропусків.
pub fn inventory_excluding(
    rev: &str,
    policy: &crate::local_tree::Policy,
    not_counted: &dyn Fn(&[u8]) -> bool,
) -> Result<Inventory, String> {
    let sha = resolve_commit(rev)?;
    let (entries, skips) = split_by_support(tree_entries(&sha)?, policy, not_counted);
    Ok(Inventory {
        sha,
        entries,
        skips,
    })
}

/// Розділяє записи на підтримувані політикою, кількості відомого коду без підтримки та виключені за
/// іменем. Різні ключі з однаковим OID лишаються різними файлами; вміст не читається.
fn split_by_support(
    all: Vec<Entry>,
    policy: &crate::local_tree::Policy,
    not_counted: &dyn Fn(&[u8]) -> bool,
) -> (Vec<Entry>, local_tree::Skips) {
    let mut entries = Vec::new();
    let mut skips = local_tree::Skips::default();
    for entry in all {
        if policy.accepts(&entry.path) {
            if !crate::generated::by_name(&entry.path) {
                entries.push(entry);
            } else if not_counted(&entry.path) {
                skips.add_generated_uncounted(&entry.path);
            } else {
                skips.add_generated(&entry.path);
            }
        } else if let Some(suffix) =
            crate::source_kind::code_suffix(&entry.path).filter(|_| !not_counted(&entry.path))
        {
            *skips.unsupported.entry(suffix).or_insert(0) += 1;
        }
    }
    skips.generated_keys.sort();
    (entries, skips)
}

/// Звичайні записи дерева коміту, що можуть збігатися з точним ключем: Git читає лише дерева вздовж
/// компонентів ключа, тож відсутні сусідні дерева (частковий клон) не заважають. Шаблони вимкнено,
/// кінцевий збіг байтів перевіряє споживач. Повертає повний SHA і записи.
pub fn entries_at(rev: &str, key: &[u8]) -> Result<(String, Vec<Entry>), String> {
    let sha = resolve_commit(rev)?;
    if key.is_empty() || key.contains(&0) {
        return Ok((sha, Vec::new()));
    }
    let mut cmd = git();
    cmd.env_remove("GIT_ICASE_PATHSPECS")
        .env_remove("GIT_GLOB_PATHSPECS")
        .env_remove("GIT_NOGLOB_PATHSPECS")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .args(["ls-tree", "-z", "--full-tree", &sha, "--"])
        .arg(local_tree::path_from_bytes(key));
    let listing = run(cmd, &format!("не вдалося прочитати дерево коміту {sha}"))?;
    Ok((sha, parse_listing(&listing)?))
}

/// Усі звичайні й виконувані `blob` повного дерева коміту.
fn tree_entries(sha: &str) -> Result<Vec<Entry>, String> {
    let mut cmd = git();
    cmd.args(["ls-tree", "-r", "-z", "--full-tree", sha]);
    let listing = run(cmd, &format!("не вдалося прочитати дерево коміту {sha}"))?;
    parse_listing(&listing)
}

/// Які умови читають ключ (підтримувані записи).
#[derive(Debug, Clone, Copy)]
pub struct Selection {
    pub check: bool,
    pub dup: bool,
}

/// Облік коду на одному боці gate: наявність коду та кількості без підтримки окремо для кожної умови.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CodeCounts {
    /// Є ключ коду в об'єднанні вибірок умов після виключень, до відсікання за підтримкою.
    pub has_code: bool,
    pub check: local_tree::Skips,
    pub dup: local_tree::Skips,
}

struct Class {
    selection: Selection,
    suffix: &'static str,
    check_skip: bool,
    dup_skip: bool,
    /// Виключення за іменем: файл не читається й не вимірюється жодною умовою.
    by_name: bool,
}

/// `None` — ключ не є кодом. `check` бере `CHECK`, його виключення шляхів застосовуються до
/// кореневого ключа; `duplication` — лише суфіксний відбір коміту (також під `target` і
/// `node_modules`).
fn classify(key: &[u8]) -> Option<Class> {
    classify_with(key, &local_tree::CHECK, &local_tree::COMPLEXITY)
}

fn classify_with(
    key: &[u8],
    check: &local_tree::Policy,
    dup: &local_tree::Policy,
) -> Option<Class> {
    let suffix = crate::source_kind::code_suffix(key)?;
    let selection = Selection {
        check: check.selects_key(key),
        dup: dup.accepts(key),
    };
    Some(Class {
        selection,
        suffix,
        check_skip: !check.accepts(key) && check.dirs_allowed(key),
        dup_skip: !selection.dup,
        by_name: crate::generated::by_name(key),
    })
}

impl CodeCounts {
    fn record(&mut self, class: &Class) {
        self.has_code = true;
        if class.check_skip {
            *self.check.unsupported.entry(class.suffix).or_insert(0) += 1;
        }
        if class.dup_skip {
            *self.dup.unsupported.entry(class.suffix).or_insert(0) += 1;
        }
        if class.by_name {
            self.record_generated(class.selection, class.suffix);
        }
    }

    /// Виключений файл рахується в кожній умові, вибірка якої його містила.
    pub fn record_generated(&mut self, selection: Selection, suffix: &'static str) {
        if selection.check {
            *self.check.generated.entry(suffix).or_insert(0) += 1;
        }
        if selection.dup {
            *self.dup.generated.entry(suffix).or_insert(0) += 1;
        }
    }
}

/// Відбір для gate: записи, що входять хоча б в одну умову. Окремий від `inventory`, щоб звіти
/// метрик зберегли свій відбір.
pub struct GateInventory {
    pub entries: Vec<Entry>,
    pub selections: Vec<Selection>,
    pub counts: CodeCounts,
}

pub fn gate_inventory(rev: &str) -> Result<GateInventory, String> {
    let sha = resolve_commit(rev)?;
    Ok(gate_entries(
        tree_entries(&sha)?,
        &local_tree::CHECK,
        &local_tree::COMPLEXITY,
    ))
}

/// Відбір записів за політиками умов. Виключені за іменем файли рахуються, але не читаються.
fn gate_entries(
    all: Vec<Entry>,
    check: &local_tree::Policy,
    dup: &local_tree::Policy,
) -> GateInventory {
    let mut inv = GateInventory {
        entries: Vec::new(),
        selections: Vec::new(),
        counts: CodeCounts::default(),
    };
    for entry in all {
        let Some(class) = classify_with(&entry.path, check, dup) else {
            continue;
        };
        inv.counts.record(&class);
        if (class.selection.check || class.selection.dup) && !class.by_name {
            inv.entries.push(entry);
            inv.selections.push(class.selection);
        }
    }
    inv
}

/// Верхня тека робочого дерева, у контексті якого розв'язується база. Аргумент мусить бути
/// фізично тією самою текою; його написання не важливе, але підтека чи корінь іншого дерева —
/// помилка. Bare-репозиторій робочого дерева не має.
pub fn worktree_root(arg: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let mut cmd = git();
    cmd.args(["rev-parse", "--is-bare-repository"]);
    let bare = run(cmd, "не вдалося визначити тип репозиторію")?;
    if bare.trim_ascii() == b"true" {
        return Err("репозиторій без робочого дерева: --path потребує робочого дерева".into());
    }
    let mut cmd = git();
    cmd.args(["rev-parse", "--show-toplevel"]);
    let mut top = run(cmd, "не вдалося визначити корінь робочого дерева")?;
    if top.last() == Some(&b'\n') {
        top.pop();
    }
    if top.is_empty() {
        return Err("не вдалося визначити корінь робочого дерева: порожня відповідь".into());
    }
    let root = local_tree::path_from_bytes(&top);
    let physical = |p: &std::path::Path| {
        std::fs::canonicalize(p)
            .map_err(|e| format!("не вдалося визначити теку {}: {e}", p.display()))
    };
    let (given, real) = (physical(arg)?, physical(&root)?);
    if given != real {
        return Err(format!(
            "{}: має бути верхньою текою робочого дерева {}",
            arg.display(),
            root.display()
        ));
    }
    Ok(root)
}

/// Перелік шляхів від кореня робочого дерева: успіх лише за статусу 0, порожнього stderr (Git
/// повідомляє про недоступні теки попередженням і все одно завершується успішно) і повних
/// NUL-завершених записів.
fn listing(args: &[&str], what: &str) -> Result<Vec<u8>, String> {
    // Git запускається з початкової теки, щоб відносні GIT_DIR/GIT_WORK_TREE лишалися чинними;
    // `--full-name` і `:/` дають шляхи від кореня дерева незалежно від місця запуску.
    // Спостерігач файлової системи з конфігурації репозиторію може виконувати довільний скрипт.
    let out = git()
        .env_remove("GIT_LITERAL_PATHSPECS")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("не вдалося запустити git: {e}"))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(format!("{what}: {}", stderr.trim()));
    }
    if !out.stderr.is_empty() {
        return Err(format!("{what}: перелік неповний: {}", stderr.trim()));
    }
    if out.stdout.last().is_some_and(|b| *b != 0) {
        return Err(format!("{what}: перелік обірвано"));
    }
    Ok(out.stdout)
}

/// Значення `core.symlinks` для репозиторію; без налаштування Git вважає посилання підтримуваними.
fn symlinks_supported() -> Result<bool, String> {
    let out = git()
        .args(["config", "--type=bool", "--get", "core.symlinks"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("не вдалося запустити git: {e}"))?;
    match out.status.code() {
        Some(0) => Ok(out.stdout.trim_ascii() != b"false"),
        Some(1) => Ok(true),
        _ => Err(format!(
            "не вдалося прочитати core.symlinks: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

/// Відбір для gate з диска: відстежувані (зокрема ігноровані) та невідстежувані неігноровані
/// шляхи за переліком Git, звичайні файли, які ще існують, без посилань, підмодулів і вкладених
/// репозиторіїв. Ключі впорядковані за байтами, без повторів.
pub struct WorktreeInventory {
    pub root: std::path::PathBuf,
    pub keys: Vec<Vec<u8>>,
    pub selections: Vec<Selection>,
    pub counts: CodeCounts,
}

pub fn worktree_inventory(arg: &std::path::Path) -> Result<WorktreeInventory, String> {
    let root = worktree_root(arg)?;
    let tracked = listing(
        &["ls-files", "-z", "--stage", "--full-name", "--", ":/"],
        "не вдалося отримати перелік відстежуваних файлів",
    )?;
    let untracked = listing(
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--full-name",
            "--",
            ":/",
        ],
        "не вдалося отримати перелік невідстежуваних файлів",
    )?;
    // true — запис не є звичайним файлом за режимом індексу. Посилання (120000) тут виняток лише
    // коли Git матеріалізує його звичайним файлом (core.symlinks=false); інакше тип визначає диск.
    let links_are_files = !symlinks_supported()?;
    let mut keys: std::collections::BTreeMap<Vec<u8>, bool> = std::collections::BTreeMap::new();
    for record in tracked.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let bad = || "неочікуваний формат переліку відстежуваних файлів".to_string();
        let tab = record.iter().position(|b| *b == b'\t').ok_or_else(bad)?;
        let meta = std::str::from_utf8(&record[..tab]).map_err(|_| bad())?;
        let mode = meta.split(' ').next().ok_or_else(bad)?;
        let skip = mode == "160000" || (mode == "120000" && links_are_files);
        *keys.entry(record[tab + 1..].to_vec()).or_default() |= skip;
    }
    for path in untracked.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        // Вкладений репозиторій Git показує як теку із завершальним роздільником.
        if path.ends_with(b"/") {
            continue;
        }
        keys.entry(path.to_vec()).or_insert(false);
    }
    let mut inv = WorktreeInventory {
        root,
        keys: Vec::new(),
        selections: Vec::new(),
        counts: CodeCounts::default(),
    };
    for (key, skip) in keys {
        let Some(class) = classify(&key) else {
            continue;
        };
        if skip {
            continue;
        }
        // Метадані читаються лише для коду; вміст непідтримуваних ключів не читається.
        let state = local_tree::file_state(&inv.root, &key);
        let supported = class.selection.check || class.selection.dup;
        let counted = if supported {
            state != local_tree::FileState::No
        } else {
            state == local_tree::FileState::Yes
        };
        if !counted {
            continue;
        }
        inv.counts.record(&class);
        if supported && !class.by_name {
            inv.keys.push(key);
            inv.selections.push(class.selection);
        }
    }
    Ok(inv)
}

/// Розв'язує ревізію як окремий аргумент Git без переписування виразу. Неоднозначні імена
/// відхиляються: Git лише попереджає про них і обирає одну з цілей, а `-c` перекриває
/// користувацьке вимкнення попередження. Неоднозначність розпізнається за словом `ambiguous` у
/// `stderr` Git.
fn resolve_commit(rev: &str) -> Result<String, String> {
    let fail = |msg: &str| format!("не вдалося розв'язати коміт {rev}: {msg}");
    let out = git()
        .args([
            "-c",
            "core.warnAmbiguousRefs=true",
            "rev-parse",
            "--verify",
            "--end-of-options",
        ])
        .arg(rev)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("не вдалося запустити git: {e}"))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(fail(stderr.trim()));
    }
    if stderr.contains("ambiguous") {
        return Err(fail(&format!("ревізія неоднозначна ({})", stderr.trim())));
    }
    let object = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if object.is_empty() {
        return Err(fail("порожня відповідь"));
    }
    // Розіменування за вже зафіксованим ідентифікатором: тег -> коміт, інші типи відхиляються.
    let mut cmd = git();
    cmd.args(["rev-parse", "--verify", "--end-of-options"])
        .arg(format!("{object}^{{commit}}"));
    let out = run(cmd, &format!("не вдалося розв'язати коміт {rev}"))?;
    let sha = String::from_utf8_lossy(&out).trim().to_string();
    if sha.is_empty() {
        return Err(fail("порожня відповідь"));
    }
    Ok(sha)
}

/// Розбирає вивід `ls-tree -z`, лишаючи всі `blob` із режимами `100644` і `100755` (посилання й
/// gitlink пропускаються); вибір за іменем лишається споживачеві. Результат відсортований за
/// байтами шляху.
fn parse_listing(listing: &[u8]) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for record in listing.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let bad = || "неочікуваний формат переліку дерева".to_string();
        let tab = record.iter().position(|b| *b == b'\t').ok_or_else(bad)?;
        let (meta, path) = (&record[..tab], &record[tab + 1..]);
        let meta = std::str::from_utf8(meta).map_err(|_| bad())?;
        let mut parts = meta.split(' ');
        let (mode, kind, oid) = match (parts.next(), parts.next(), parts.next()) {
            (Some(m), Some(k), Some(o)) => (m, k, o),
            _ => return Err(bad()),
        };
        if kind == "blob" && matches!(mode, "100644" | "100755") {
            entries.push(Entry {
                path: path.to_vec(),
                oid: oid.to_string(),
            });
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

/// Читає вміст кожного запису за ідентифікатором його об'єкта; результат
/// відповідає порядку `entries`.
pub fn read_contents(entries: &[Entry]) -> Vec<Result<Vec<u8>, ReadError>> {
    let mut results: Vec<Result<Vec<u8>, ReadError>> = Vec::with_capacity(entries.len());
    read_batch(entries, &mut results);
    // Збій пакета обриває решту відповідей, тому непрочитані об'єкти перевіряємо поодинці.
    for entry in &entries[results.len()..] {
        results.push(read_single(&entry.oid));
    }
    results
}

fn read_single(oid: &str) -> Result<Vec<u8>, ReadError> {
    let mut cmd = git();
    cmd.args(["cat-file", "blob", oid]).stderr(Stdio::null());
    run(cmd, "").map_err(|_| ReadError)
}

/// Дописує до `results` відповіді пакета до першого збою протоколу чи процесу.
fn read_batch(entries: &[Entry], results: &mut Vec<Result<Vec<u8>, ReadError>>) {
    if entries.is_empty() {
        return;
    }
    let spawned = git()
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else { return };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return;
    };
    let request: String = entries.iter().map(|e| format!("{}\n", e.oid)).collect();
    // Запис у окремому потоці, щоб великі відповіді не блокувалися на заповненому каналі.
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(request.as_bytes());
    });

    let mut reader = BufReader::new(stdout);
    for entry in entries {
        match read_one(&mut reader, &entry.oid) {
            Some(item) => results.push(item),
            None => break,
        }
    }
    drop(reader);
    let _ = child.kill();
    let _ = child.wait();
    let _ = writer.join();
}

/// `None` — потік обірвано або сформовано неочікувано; об'єкт слід перечитати окремо.
fn read_one(
    reader: &mut BufReader<std::process::ChildStdout>,
    oid: &str,
) -> Option<Result<Vec<u8>, ReadError>> {
    let mut header = String::new();
    if reader.read_line(&mut header).ok()? == 0 || !header.ends_with('\n') {
        return None;
    }
    let mut parts = header.trim_end_matches('\n').split(' ');
    if parts.next()? != oid {
        return None;
    }
    let kind = parts.next()?;
    if kind == "missing" {
        return Some(Err(ReadError));
    }
    let size: usize = parts.next()?.parse().ok()?;
    let mut content = Vec::new();
    reader
        .by_ref()
        .take(size as u64)
        .read_to_end(&mut content)
        .ok()?;
    let mut lf = [0u8; 1];
    reader.read_exact(&mut lf).ok()?;
    if content.len() != size || lf[0] != b'\n' {
        return None;
    }
    Some(if kind == "blob" {
        Ok(content)
    } else {
        Err(ReadError)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Виявляє змішування вибірок умов: `check` виключає вкладений target і node_modules, дублювання ні.
    #[test]
    fn classify_keeps_conditions_apart() {
        let counts = |keys: &[&[u8]]| {
            let mut c = CodeCounts::default();
            for k in keys {
                if let Some(class) = classify(k) {
                    c.record(&class);
                }
            }
            c
        };
        let c = counts(&[
            b"a.py",
            b"target/b.py",
            b"node_modules/x/c.go",
            b"d/.git/e.py",
            b"notes.md",
            b"A.PY",
            b"ok.ts",
        ]);
        assert!(c.has_code);
        assert_eq!(
            c.check.unsupported.into_iter().collect::<Vec<_>>(),
            [(".py", 1)]
        );
        assert_eq!(
            c.dup.unsupported.into_iter().collect::<Vec<_>>(),
            [(".go", 1), (".py", 3)]
        );
        assert!(!counts(&[b"notes.md", b"A.PY"]).has_code);
    }

    #[test]
    fn unsupported_code_is_counted_per_key_even_with_equal_oid() {
        let oid = "0".repeat(40);
        let listing = |mode: &str, kind: &str, path: &[u8]| {
            let mut r = format!("{mode} {kind} {oid}\t").into_bytes();
            r.extend_from_slice(path);
            r.push(0);
            r
        };
        let mut raw = Vec::new();
        for (mode, kind, path) in [
            ("100644", "blob", &b"a.py"[..]),
            ("100755", "blob", b"target/b.py"),
            ("100644", "blob", b"node_modules/x/c.go"),
            ("120000", "blob", b"link.py"),
            ("160000", "commit", b"sub.py"),
            ("100644", "blob", b"notes.md"),
            ("100644", "blob", b"A.PY"),
            ("100644", "blob", b"\xff/d.ts"),
            ("100644", "blob", b"e.rs"),
        ] {
            raw.extend(listing(mode, kind, path));
        }
        let all = parse_listing(&raw).unwrap();
        let (entries, skips) = split_by_support(all, &local_tree::LOC, &|_| false);
        let kept: Vec<&[u8]> = entries.iter().map(|e| e.path.as_slice()).collect();
        assert_eq!(kept, [&b"e.rs"[..], b"\xff/d.ts"]);
        let pairs: Vec<_> = skips.unsupported.into_iter().collect();
        assert_eq!(pairs, [(".go", 1), (".py", 2)]);
    }

    const FAMILY: local_tree::Policy = local_tree::Policy {
        typescript: false,
        js_family: false,
        extra_suffixes: &[b".js", b".ts"],
        skip_nested_dirs: &[],
        rust_skip_nested_dirs: &[],
    };
    const FAMILY_CHECK: local_tree::Policy = local_tree::Policy {
        skip_nested_dirs: &["build"],
        ..FAMILY
    };

    fn entries_of(paths: &[&[u8]]) -> Vec<Entry> {
        paths
            .iter()
            .map(|p| Entry {
                path: p.to_vec(),
                oid: "0".repeat(40),
            })
            .collect()
    }

    // Виявляє читання виключених за іменем, облік старих суфіксів і втрату ключів для LCOV.
    #[test]
    fn name_exclusion_is_counted_per_key_with_equal_oid() {
        let all = entries_of(&[
            b"a.min.js",
            b"b.min.js",
            b"c.js",
            b"d.min.ts",
            b"t/e.min.js",
        ]);
        let (entries, skips) = split_by_support(all, &FAMILY, &|k| k.starts_with(b"t/"));
        let kept: Vec<&[u8]> = entries.iter().map(|e| e.path.as_slice()).collect();
        assert_eq!(kept, [&b"c.js"[..], b"d.min.ts"]);
        assert_eq!(
            skips.generated.into_iter().collect::<Vec<_>>(),
            [(".js", 2)]
        );
        assert_eq!(
            skips.generated_keys,
            [
                b"a.min.js".to_vec(),
                b"b.min.js".to_vec(),
                b"t/e.min.js".to_vec()
            ]
        );
    }

    // Виявляє змішування умов gate: виключений файл рахується лише там, де його вибірка містила ключ,
    // а ознака наявності коду не залежить від виключення.
    #[test]
    fn gate_counts_generated_per_condition_and_keeps_has_code() {
        let all = entries_of(&[b"a.min.js", b"build/b.min.js", b"build/c.js", b"d.js"]);
        let inv = gate_entries(all, &FAMILY_CHECK, &FAMILY);
        let kept: Vec<&[u8]> = inv.entries.iter().map(|e| e.path.as_slice()).collect();
        assert_eq!(kept, [&b"build/c.js"[..], b"d.js"]);
        assert!(inv.counts.has_code);
        assert_eq!(
            inv.counts.check.generated.into_iter().collect::<Vec<_>>(),
            [(".js", 1)]
        );
        assert_eq!(
            inv.counts.dup.generated.into_iter().collect::<Vec<_>>(),
            [(".js", 2)]
        );
        let only = gate_entries(entries_of(&[b"a.min.js"]), &FAMILY_CHECK, &FAMILY);
        assert!(only.entries.is_empty() && only.counts.has_code);
    }
}
