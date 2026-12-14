//! Вікно історії та частота змін файлів зафіксованого коміту за локальним графом Git.
//!
//! Модуль не довантажує об'єкти й не покладається на налаштування Git користувача: будь-яка
//! неповнота графа чи порівняння дерев — помилка, а не нульова частота.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::process::Stdio;

use crate::git_tree::git;

const SECONDS_PER_DAY: i64 = 86_400;

#[derive(Debug, PartialEq, Eq)]
pub struct Window {
    pub days: u64,
    pub from: i64,
    pub to: i64,
    pub commits: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct History {
    pub window: Window,
    /// Кількість змін для кожного запитаного шляху (байти шляху від кореня дерева).
    pub changes: BTreeMap<Vec<u8>, u64>,
}

/// Вікно й `changes` для поточних файлів `paths` коміту `sha` (повний SHA).
pub fn analyze(sha: &str, days: u64, paths: &[Vec<u8>]) -> Result<History, String> {
    ensure_not_shallow()?;
    let graph = read_graph(sha)?;
    let plan = Plan::new(&graph, sha, days)?;
    let shadow = Shadow::create()?;
    let empty_tree = std::cell::OnceCell::new();
    trace(&graph, &plan, paths, |parent, child| {
        let base = match parent {
            Some(p) => p.to_string(),
            None => match empty_tree.get() {
                Some(t) => String::clone(t),
                None => {
                    let t = empty_tree_oid()?;
                    let _ = empty_tree.set(t.clone());
                    t
                }
            },
        };
        diff_trees(&shadow, &base, child)
    })
}

fn window_from(to: i64, days: u64) -> Result<i64, String> {
    let overflow = || format!("межа вікна для --days {days} виходить за допустимий діапазон");
    let span = i64::try_from(days)
        .ok()
        .and_then(|d| d.checked_mul(SECONDS_PER_DAY))
        .ok_or_else(overflow)?;
    to.checked_sub(span).ok_or_else(overflow)
}

fn ensure_not_shallow() -> Result<(), String> {
    let out = git()
        .args(["rev-parse", "--is-shallow-repository"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("не вдалося запустити git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "не вдалося перевірити повноту історії: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    match out.stdout.trim_ascii() {
        b"false" => Ok(()),
        b"true" => Err("історія неповна: shallow-репозиторій".to_string()),
        _ => Err("не вдалося перевірити повноту історії: неочікувана відповідь git".to_string()),
    }
}

#[derive(Debug)]
struct Commit {
    oid: String,
    /// Дата комітера, секунди Unix.
    committed: i64,
    parents: Vec<String>,
}

fn read_graph(sha: &str) -> Result<Vec<Commit>, String> {
    let out = git()
        .args(["rev-list", "--parents", "--format=%ct", sha])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("не вдалося запустити git: {e}"))?;
    if !out.status.success() || !out.stderr.is_empty() {
        return Err(format!(
            "не вдалося прочитати граф комітів {sha}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_graph(&out.stdout)
}

/// Розбирає вивід `rev-list --parents --format=%ct`: рядок `commit <oid> <parents…>`, далі дата.
fn parse_graph(raw: &[u8]) -> Result<Vec<Commit>, String> {
    let bad = |what: &str| format!("граф комітів обірваний чи некоректний: {what}");
    let text = std::str::from_utf8(raw).map_err(|_| bad("не UTF-8"))?;
    if !text.is_empty() && !text.ends_with('\n') {
        return Err(bad("немає завершального переведення рядка"));
    }
    let mut lines = text.lines();
    let mut commits = Vec::new();
    while let Some(head) = lines.next() {
        let mut parts = head
            .strip_prefix("commit ")
            .ok_or_else(|| bad("очікувано рядок commit"))?
            .split(' ');
        let oid = parts
            .next()
            .filter(|o| !o.is_empty())
            .ok_or_else(|| bad("порожній OID"))?;
        let date = lines.next().ok_or_else(|| bad("немає дати"))?;
        let committed = date.parse::<i64>().map_err(|_| bad("дата не є числом"))?;
        commits.push(Commit {
            oid: oid.to_string(),
            committed,
            parents: parts.map(str::to_string).collect(),
        });
    }
    Ok(commits)
}

fn empty_tree_oid() -> Result<String, String> {
    let out = git()
        .args(["hash-object", "-t", "tree", "--stdin"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("не вдалося запустити git: {e}"))?;
    let oid = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || oid.is_empty() {
        return Err("не вдалося визначити порожнє дерево".to_string());
    }
    Ok(oid)
}

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Added,
    Modified,
    Deleted,
    Renamed { old_path: Vec<u8> },
}

#[derive(Debug, PartialEq, Eq)]
struct Change {
    kind: Kind,
    old_oid: String,
    new_oid: String,
    /// Режими об'єктів у вісімковому записі Git; для `Added` старий — нульовий, для `Deleted` новий.
    // Споживач — зіставлення функцій (function_history).
    #[allow(dead_code)]
    old_mode: String,
    #[allow(dead_code)]
    new_mode: String,
    /// Ім'я в новому дереві (для `Deleted` — старе).
    path: Vec<u8>,
}

/// Тип об'єкта за режимом Git: виконуваний біт типу не змінює.
#[allow(dead_code)] // Споживач — зіставлення функцій (function_history).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum ObjectType {
    Regular,
    Symlink,
    Gitlink,
    Tree,
    Absent,
    Other,
}

#[allow(dead_code)] // Споживач — зіставлення функцій (function_history).
fn object_type(mode: &str) -> ObjectType {
    match mode {
        "100644" | "100755" => ObjectType::Regular,
        "120000" => ObjectType::Symlink,
        "160000" => ObjectType::Gitlink,
        "040000" | "40000" => ObjectType::Tree,
        "000000" => ObjectType::Absent,
        _ => ObjectType::Other,
    }
}

impl Change {
    /// Замінено тип об'єкта (звичайний файл ↔ symlink тощо), а не лише виконуваний біт.
    #[allow(dead_code)] // Споживач — зіставлення функцій (function_history).
    fn type_changed(&self) -> bool {
        object_type(&self.old_mode) != object_type(&self.new_mode)
    }
}

/// Тимчасовий bare-каталог Git, що лише читає об'єкти реального репозиторію через alternates.
/// Так порівняння не бачить `info/attributes`, `.gitattributes` і конфігурації репозиторію та
/// користувача: драйвер diff із `binary` змінив би підрахунок подібності для перейменування.
struct Shadow(std::path::PathBuf);

impl Shadow {
    fn create() -> Result<Self, String> {
        let fail = |e: &dyn std::fmt::Display| {
            format!("не вдалося підготувати ізольоване порівняння: {e}")
        };
        let query = |args: &[&str]| -> Result<String, String> {
            let out = git()
                .args(args)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| fail(&e))?;
            if !out.status.success() {
                return Err(fail(&String::from_utf8_lossy(&out.stderr).trim()));
            }
            String::from_utf8(out.stdout)
                .map(|s| s.trim_end_matches('\n').to_string())
                .map_err(|e| fail(&e))
        };
        let objects = query(&[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ])?;
        let format = query(&["rev-parse", "--show-object-format"])?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("osavul-diff-{}-{nanos}", std::process::id()));
        let shadow = Shadow(dir);
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(shadow.0.join("objects/info"))?;
            std::fs::create_dir_all(shadow.0.join("refs"))?;
            std::fs::write(shadow.0.join("HEAD"), "ref: refs/heads/none\n")?;
            let mut config = String::from(
                "[core]\n\trepositoryformatversion = 0\n\tbare = true\n\tattributesFile = /dev/null\n",
            );
            if format != "sha1" {
                config = format!(
                    "[core]\n\trepositoryformatversion = 1\n\tbare = true\n\tattributesFile = /dev/null\n[extensions]\n\tobjectformat = {format}\n"
                );
            }
            std::fs::write(shadow.0.join("config"), config)?;
            std::fs::write(
                shadow.0.join("objects/info/alternates"),
                format!("{objects}\n"),
            )
        };
        write().map_err(|e| fail(&e))?;
        Ok(shadow)
    }

    fn git(&self) -> std::process::Command {
        let mut cmd = git();
        cmd.env("GIT_DIR", &self.0)
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_OBJECT_DIRECTORY")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env_remove("GIT_CONFIG_COUNT")
            .env_remove("GIT_CONFIG_PARAMETERS")
            .env_remove("GIT_ATTR_SOURCE");
        // `--attr-source` є лише з Git 2.40, тому ізоляція атрибутів тримається на будові
        // Shadow: bare-каталог без `info/attributes`, неіснуючий HEAD і порожній `core.attributesFile`.
        cmd
    }
}

impl Drop for Shadow {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Порівняння повних дерев: явні перейменування від 50 %, без копій, зовнішнього diff і textconv.
/// `-l0` у Git означає внутрішню межу, а не відсутність ліміту; пропущений пошук Git
/// повідомляє в stderr, і це — відмова.
fn diff_trees(shadow: &Shadow, base: &str, child: &str) -> Result<Vec<Change>, String> {
    let what = format!("не вдалося порівняти дерева {base}..{child}");
    let out = shadow
        .git()
        .args([
            "diff",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-relative",
            "--ignore-submodules=none",
            "-M50%",
            "-l0",
            base,
            child,
            "--",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("не вдалося запустити git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{what}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    if !out.stderr.is_empty() {
        return Err(format!(
            "{what}: порівняння неповне: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_diff(&out.stdout).map_err(|e| format!("{what}: {e}"))
}

/// Розбирає `git diff --raw -z --no-abbrev`: `:<mode> <mode> <oid> <oid> <status>\0<path>\0`,
/// для перейменування — ще один шлях.
fn parse_diff(raw: &[u8]) -> Result<Vec<Change>, String> {
    let bad = |what: &str| format!("обірваний чи некоректний запис порівняння: {what}");
    if raw.last().is_some_and(|b| *b != 0) {
        return Err(bad("немає завершального NUL"));
    }
    let mut fields = raw.split(|b| *b == 0);
    let mut changes = Vec::new();
    while let Some(meta) = fields.next() {
        if meta.is_empty() {
            // Єдиний допустимий порожній фрагмент — залишок після останнього NUL.
            if fields.next().is_some() {
                return Err(bad("порожній заголовок"));
            }
            break;
        }
        let meta = std::str::from_utf8(meta).map_err(|_| bad("заголовок не UTF-8"))?;
        let meta = meta.strip_prefix(':').ok_or_else(|| bad("немає ':'"))?;
        let parts: Vec<&str> = meta.split(' ').collect();
        let [old_mode, new_mode, old_oid, new_oid, status] = parts[..] else {
            return Err(bad("неочікувана кількість полів"));
        };
        let full_oid =
            |o: &str| matches!(o.len(), 40 | 64) && o.bytes().all(|b| b.is_ascii_hexdigit());
        if !full_oid(old_oid) || !full_oid(new_oid) {
            return Err(bad("OID не повний"));
        }
        let mut next_path = || {
            fields
                .next()
                .filter(|p| !p.is_empty())
                .map(<[u8]>::to_vec)
                .ok_or_else(|| bad("немає шляху"))
        };
        let (kind, path) = match status.as_bytes().first() {
            Some(b'A') if status == "A" => (Kind::Added, next_path()?),
            Some(b'M' | b'T') if status.len() == 1 => (Kind::Modified, next_path()?),
            Some(b'D') if status == "D" => (Kind::Deleted, next_path()?),
            Some(b'R') if status[1..].bytes().all(|b| b.is_ascii_digit()) => {
                let old_path = next_path()?;
                (Kind::Renamed { old_path }, next_path()?)
            }
            _ => return Err(bad("невідомий статус")),
        };
        changes.push(Change {
            kind,
            old_oid: old_oid.to_string(),
            new_oid: new_oid.to_string(),
            old_mode: old_mode.to_string(),
            new_mode: new_mode.to_string(),
            path,
        });
    }
    Ok(changes)
}

/// Спільне планування обходу: вікно, порядок «дитина раніше за батьків» і потрібні ребра.
/// Файловий і функційний підрахунки читають один і той самий план.
struct Plan {
    days: u64,
    from: i64,
    to: i64,
    tip: usize,
    parents: Vec<Vec<usize>>,
    /// Коміти від нащадків до предків: коміт іде після всіх своїх дітей.
    order: Vec<usize>,
    /// Придатний коміт: щонайбільше один батько й дата від `from`.
    selected: Vec<bool>,
    /// З коміту досяжний (включно з ним) придатний коміт.
    reaches_selected: Vec<bool>,
}

/// Ребро дитина → батько (`None` — порожнє дерево кореня).
struct Edge {
    parent: Option<usize>,
    /// Порівняння визначає внесок дитини або веде до придатного коміту на гілці батька.
    // Споживач — функційна історія (function_history).
    #[allow(dead_code)]
    needed: bool,
}

impl Plan {
    fn new(graph: &[Commit], tip: &str, days: u64) -> Result<Self, String> {
        let index: HashMap<&str, usize> = graph
            .iter()
            .enumerate()
            .map(|(i, c)| (c.oid.as_str(), i))
            .collect();
        let mut parents: Vec<Vec<usize>> = Vec::with_capacity(graph.len());
        let mut pending = vec![0usize; graph.len()];
        for c in graph {
            let mut ids = Vec::new();
            for p in &c.parents {
                let &i = index
                    .get(p.as_str())
                    .ok_or_else(|| format!("граф комітів неповний: немає батька {p}"))?;
                pending[i] += 1;
                ids.push(i);
            }
            parents.push(ids);
        }
        let tip = *index
            .get(tip)
            .ok_or_else(|| format!("історія коміту {tip}: коміт відсутній у графі"))?;
        let to = graph[tip].committed;
        let from = window_from(to, days)?;

        let mut order = Vec::with_capacity(graph.len());
        let mut queue = VecDeque::from([tip]);
        while let Some(i) = queue.pop_front() {
            order.push(i);
            for &p in &parents[i] {
                pending[p] -= 1;
                if pending[p] == 0 {
                    queue.push_back(p);
                }
            }
        }
        let selected: Vec<bool> = graph
            .iter()
            .map(|c| c.committed >= from && c.parents.len() <= 1)
            .collect();
        let mut reaches_selected = selected.clone();
        for &i in order.iter().rev() {
            if !reaches_selected[i] && parents[i].iter().any(|&p| reaches_selected[p]) {
                reaches_selected[i] = true;
            }
        }
        Ok(Self {
            days,
            from,
            to,
            tip,
            parents,
            order,
            selected,
            reaches_selected,
        })
    }

    fn edges(&self, i: usize) -> Vec<Edge> {
        if self.parents[i].is_empty() {
            return vec![Edge {
                parent: None,
                needed: self.selected[i],
            }];
        }
        self.parents[i]
            .iter()
            .map(|&p| Edge {
                parent: Some(p),
                needed: self.selected[i] || self.reaches_selected[p],
            })
            .collect()
    }

    /// `window.commits` рахує придатні коміти всього досяжного графа, незалежно від кандидатів.
    fn window(&self) -> Window {
        Window {
            days: self.days,
            from: self.from,
            to: self.to,
            commits: self.selected.iter().filter(|s| **s).count() as u64,
        }
    }
}

/// Імена активних файлів на коміті: ім'я в цьому коміті → індекси поточних файлів.
type State = BTreeMap<Vec<u8>, BTreeSet<usize>>;

/// Обхід від нащадків до батьків. `diff(батько, дитина)` повертає порівняння дерев; `None` —
/// порожнє дерево кореня.
fn trace(
    graph: &[Commit],
    plan: &Plan,
    paths: &[Vec<u8>],
    mut diff: impl FnMut(Option<&str>, &str) -> Result<Vec<Change>, String>,
) -> Result<History, String> {
    let unique: BTreeSet<&Vec<u8>> = paths.iter().collect();
    let files: Vec<&Vec<u8>> = unique.into_iter().collect();
    let mut counts = vec![0u64; files.len()];
    let mut start = State::new();
    for (id, path) in files.iter().enumerate() {
        start.entry((*path).clone()).or_default().insert(id);
    }
    let mut states: Vec<Option<State>> = vec![None; graph.len()];
    states[plan.tip] = Some(start);

    for &i in &plan.order {
        let state = states[i].take().unwrap_or_default();
        let commit = &graph[i];
        // Злиття не дає змін; предки поза вікном проходяться, але не рахуються.
        let selected = plan.selected[i];
        // Один коміт дає файлові щонайбільше одну зміну, хоч би під якими іменами він його бачив.
        let mut counted: BTreeSet<usize> = BTreeSet::new();
        if !state.is_empty() {
            // Файловий режим чинно читає всі ребра, щоб зберегти умови відмови Git.
            for edge in plan.edges(i) {
                let parent = edge.parent;
                let changes = diff(parent.map(|p| graph[p].oid.as_str()), &commit.oid)?;
                let by_name: HashMap<&[u8], &Change> = changes
                    .iter()
                    .filter(|c| c.kind != Kind::Deleted)
                    .map(|c| (c.path.as_slice(), c))
                    .collect();
                for (name, ids) in &state {
                    let carried = match by_name.get(name.as_slice()) {
                        None => Some(name.clone()),
                        Some(change) => match &change.kind {
                            // Створення завершує гілку; рахується лише у відібраному коміті.
                            Kind::Added => {
                                if selected {
                                    counted.extend(ids);
                                }
                                None
                            }
                            Kind::Modified | Kind::Renamed { .. } => {
                                if selected && change.old_oid != change.new_oid {
                                    counted.extend(ids);
                                }
                                match &change.kind {
                                    Kind::Renamed { old_path } => Some(old_path.clone()),
                                    _ => Some(name.clone()),
                                }
                            }
                            Kind::Deleted => None,
                        },
                    };
                    if let (Some(p), Some(carried)) = (parent, carried) {
                        states[p]
                            .get_or_insert_with(State::new)
                            .entry(carried)
                            .or_default()
                            .extend(ids.iter().copied());
                    }
                }
            }
        }
        for id in counted {
            counts[id] += 1;
        }
    }

    Ok(History {
        window: plan.window(),
        changes: files.iter().copied().cloned().zip(counts).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const Z: &str = "0000000000000000000000000000000000000000";

    fn commit(oid: &str, committed: i64, parents: &[&str]) -> Commit {
        Commit {
            oid: oid.into(),
            committed,
            parents: parents.iter().map(|p| p.to_string()).collect(),
        }
    }

    fn change(kind: Kind, old: &str, new: &str, path: &str) -> Change {
        Change {
            kind,
            old_oid: old.into(),
            new_oid: new.into(),
            old_mode: "100644".into(),
            new_mode: "100644".into(),
            path: path.as_bytes().to_vec(),
        }
    }

    fn renamed(old: &str) -> Kind {
        Kind::Renamed {
            old_path: old.as_bytes().to_vec(),
        }
    }

    type Diff<'a> = ((Option<&'a str>, &'a str), Vec<Change>);

    /// Прогон на синтетичних порівняннях: ключ — (батько, дитина).
    fn run(graph: &[Commit], tip: &str, days: u64, paths: &[&str], diffs: Vec<Diff>) -> History {
        let plan = Plan::new(graph, tip, days).unwrap();
        let paths: Vec<Vec<u8>> = paths.iter().map(|p| p.as_bytes().to_vec()).collect();
        let mut diffs: HashMap<(Option<String>, String), Vec<Change>> = diffs
            .into_iter()
            .map(|((p, c), v)| ((p.map(String::from), c.to_string()), v))
            .collect();
        trace(graph, &plan, &paths, |p, c| {
            Ok(diffs
                .remove(&(p.map(String::from), c.to_string()))
                .unwrap_or_default())
        })
        .unwrap()
    }

    fn count(h: &History, path: &str) -> u64 {
        h.changes[path.as_bytes()]
    }

    #[test]
    fn window_bounds_are_exact_and_checked() {
        assert_eq!(window_from(1_000_000, 2), Ok(1_000_000 - 172_800));
        assert_eq!(window_from(10, 1), Ok(10 - 86_400));
        assert!(window_from(0, u64::MAX).is_err());
        assert!(window_from(i64::MIN, 1).is_err());
        assert!(window_from(0, (i64::MAX / 86_400) as u64 + 1).is_err());
    }

    #[test]
    fn graph_records_keep_parents_and_dates() {
        let raw = b"commit c2 c1 c0\n300\ncommit c1\n-5\n";
        let graph = parse_graph(raw).unwrap();
        assert_eq!(graph[0].parents, ["c1", "c0"]);
        assert_eq!((graph[0].committed, graph[1].committed), (300, -5));
        assert!(graph[1].parents.is_empty());
        assert!(parse_graph(b"commit c1\n").is_err());
        assert!(parse_graph(b"commit c1\n12").is_err());
        assert!(parse_graph(b"commit c1\nx\n").is_err());
    }

    #[test]
    fn raw_records_keep_bytes_of_both_names_and_full_oids() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let mut raw = Vec::new();
        raw.extend(format!(":100644 100644 {a} {b} R075\0").bytes());
        raw.extend(b"old\xff.ts\0new\xfe.ts\0");
        raw.extend(format!(":000000 100644 {Z} {b} A\0n.ts\0").bytes());
        raw.extend(format!(":100644 000000 {a} {Z} D\0d.ts\0").bytes());
        raw.extend(format!(":100644 100755 {a} {a} M\0m.ts\0").bytes());
        let changes = parse_diff(&raw).unwrap();
        assert_eq!(changes.len(), 4);
        assert_eq!(
            changes[0].kind,
            Kind::Renamed {
                old_path: b"old\xff.ts".to_vec()
            }
        );
        assert_eq!(changes[0].path, b"new\xfe.ts");
        assert_eq!(
            (changes[0].old_oid.as_str(), changes[0].new_oid.as_str()),
            (a.as_str(), b.as_str())
        );
        assert_eq!(changes[1].kind, Kind::Added);
        assert_eq!(changes[2].kind, Kind::Deleted);
        assert_eq!(changes[3].kind, Kind::Modified);
        assert_eq!(
            (changes[3].old_mode.as_str(), changes[3].new_mode.as_str()),
            ("100644", "100755")
        );
        // Виконуваний біт — не заміна типу об'єкта; звичайний файл → symlink — заміна.
        assert!(!changes[3].type_changed());
        let swap = format!(":100644 120000 {a} {b} T\0s.ts\0");
        let swapped = parse_diff(swap.as_bytes()).unwrap();
        assert!(swapped[0].type_changed());
        assert!(changes[1].type_changed());
        assert!(parse_diff(b"").unwrap().is_empty());
    }

    #[test]
    fn truncated_or_unknown_raw_records_are_rejected() {
        let a = "a".repeat(40);
        let head = format!(":100644 100644 {a} {a} M\0");
        assert!(parse_diff(format!("{head}p.ts").as_bytes()).is_err());
        assert!(parse_diff(head.as_bytes()).is_err());
        let rename = format!(":100644 100644 {a} {a} R100\0old\0");
        assert!(parse_diff(rename.as_bytes()).is_err());
        let copy = format!(":100644 100644 {a} {a} C100\0o\0n\0");
        assert!(parse_diff(copy.as_bytes()).is_err());
        assert!(parse_diff(b":100644 100644 a b M\0p\0").is_err());
        assert!(parse_diff(b"\0\0").is_err());
    }

    #[test]
    fn window_counts_boundary_late_ancestor_and_untouched_commits() {
        let day = 86_400;
        let graph = [
            commit("c3", 1000 + day, &["c2"]),
            commit("c2", 1000, &["c1"]),
            commit("c1", 1000 - day - 1, &["c0"]),
            commit("c0", 1000 + 5, &[]),
        ];
        let h = run(&graph, "c3", 1, &["f.ts"], vec![]);
        assert_eq!(
            h.window,
            Window {
                days: 1,
                from: 1000,
                to: 1000 + day,
                commits: 3
            }
        );
        assert_eq!(count(&h, "f.ts"), 0);
    }

    #[test]
    fn empty_path_set_yields_same_window() {
        let graph = [commit("b", 100, &["a"]), commit("a", 50, &[])];
        let with = run(&graph, "b", 1, &["f.ts"], vec![]);
        let without = run(&graph, "b", 1, &[], vec![]);
        assert_eq!(with.window, without.window);
        assert!(without.changes.is_empty());
    }

    #[test]
    fn ancestor_in_window_is_found_behind_older_descendant() {
        // c2 (до вікна) стоїть між tip і c1, але c1 датований у вікні.
        let graph = [
            commit("c3", 10_000_000, &["c2"]),
            commit("c2", 1, &["c1"]),
            commit("c1", 10_000_000 - 100, &[]),
        ];
        let h = run(
            &graph,
            "c3",
            1,
            &["f.ts"],
            vec![
                ((Some("c2"), "c3"), vec![]),
                (
                    (Some("c1"), "c2"),
                    vec![change(Kind::Modified, "a", "b", "f.ts")],
                ),
                ((None, "c1"), vec![change(Kind::Added, Z, "a", "f.ts")]),
            ],
        );
        assert_eq!(count(&h, "f.ts"), 1);
        assert_eq!(h.window.commits, 2);
    }

    #[test]
    fn plan_marks_edges_that_can_change_the_counter() {
        let day = 86_400;
        // tip (у вікні) → old (поза) → in (у вікні, предок за старішим) → deep (поза) → root.
        let graph = [
            commit("tip", 10 * day, &["old"]),
            commit("old", 1, &["in"]),
            commit("in", 10 * day - 5, &["deep"]),
            commit("deep", 2, &["root"]),
            commit("root", 1, &[]),
        ];
        let plan = Plan::new(&graph, "tip", 1).unwrap();
        let needed = |i: usize| -> Vec<bool> { plan.edges(i).iter().map(|e| e.needed).collect() };
        assert_eq!(needed(0), [true]); // дитина придатна
        assert_eq!(needed(1), [true]); // веде до придатного `in`
        assert_eq!(needed(2), [true]); // `in` придатний
        assert_eq!(needed(3), [false]); // далі лише старі коміти
        assert_eq!(needed(4), [false]); // корінь поза вікном
        assert_eq!(plan.window().commits, 2);
    }

    #[test]
    fn plan_window_is_independent_of_paths_and_includes_late_commits() {
        let graph = [
            commit("m", 100, &["a", "b"]),
            commit("a", 100 + 86_400 * 3, &["r"]),
            commit("b", 100 - 86_400, &["r"]),
            commit("r", 100 - 86_400 - 1, &[]),
        ];
        let plan = Plan::new(&graph, "m", 1).unwrap();
        // Злиття не рахується; `a` пізніший за `to`, `b` рівно на `from`.
        assert_eq!(plan.window().commits, 2);
        assert_eq!(plan.order.len(), 4);
        assert_eq!(plan.order[0], 0);
        assert_eq!(plan.order[3], 3);
        // Merge має ребра до обох батьків.
        assert_eq!(plan.edges(0).len(), 2);
        assert_eq!(plan.edges(3).len(), 1);
    }

    #[test]
    fn creation_ends_branch_even_outside_window() {
        let graph = [
            commit("c3", 1_000_000, &["c2"]),
            commit("c2", 1_000_000 - 10, &["c1"]),
            commit("c1", 1_000_000 - 20, &[]),
        ];
        let h = run(
            &graph,
            "c3",
            1,
            &["f.ts"],
            vec![
                (
                    (Some("c2"), "c3"),
                    vec![change(Kind::Modified, "b", "c", "f.ts")],
                ),
                (
                    (Some("c1"), "c2"),
                    vec![change(Kind::Added, Z, "b", "f.ts")],
                ),
                // Давніший файл із тим самим шляхом сюди не додається.
                ((None, "c1"), vec![change(Kind::Added, Z, "a", "f.ts")]),
            ],
        );
        assert_eq!(count(&h, "f.ts"), 2);
    }

    #[test]
    fn creation_before_window_is_not_counted() {
        let graph = [commit("b", 10_000_000, &["a"]), commit("a", 1, &[])];
        let h = run(
            &graph,
            "b",
            1,
            &["f.ts"],
            vec![((None, "a"), vec![change(Kind::Added, Z, "x", "f.ts")])],
        );
        assert_eq!(count(&h, "f.ts"), 0);
    }

    #[test]
    fn rename_carries_history_and_counts_only_content_changes() {
        let graph = [
            commit("c3", 300, &["c2"]),
            commit("c2", 200, &["c1"]),
            commit("c1", 100, &[]),
        ];
        let diffs = |content_changed: bool| {
            let new = if content_changed { "b" } else { "a" };
            vec![
                ((Some("c2"), "c3"), vec![]),
                (
                    (Some("c1"), "c2"),
                    vec![change(renamed("old.js"), "a", new, "new.ts")],
                ),
                ((None, "c1"), vec![change(Kind::Added, Z, "a", "old.js")]),
            ]
        };
        let pure = run(&graph, "c3", 1, &["new.ts"], diffs(false));
        assert_eq!(count(&pure, "new.ts"), 1);
        let edited = run(&graph, "c3", 1, &["new.ts"], diffs(true));
        assert_eq!(count(&edited, "new.ts"), 2);
    }

    #[test]
    fn mode_only_change_adds_nothing() {
        let graph = [commit("b", 200, &["a"]), commit("a", 100, &[])];
        let h = run(
            &graph,
            "b",
            1,
            &["f.ts"],
            vec![
                (
                    (Some("a"), "b"),
                    vec![change(Kind::Modified, "x", "x", "f.ts")],
                ),
                ((None, "a"), vec![change(Kind::Added, Z, "x", "f.ts")]),
            ],
        );
        assert_eq!(count(&h, "f.ts"), 1);
    }

    #[test]
    fn copy_gets_own_history_from_creation() {
        // Копія src.ts → copy.ts не простежується: у c2 вона просто створена.
        let graph = [commit("c2", 200, &["c1"]), commit("c1", 100, &[])];
        let h = run(
            &graph,
            "c2",
            1,
            &["src.ts", "copy.ts"],
            vec![
                (
                    (Some("c1"), "c2"),
                    vec![change(Kind::Added, Z, "a", "copy.ts")],
                ),
                ((None, "c1"), vec![change(Kind::Added, Z, "a", "src.ts")]),
            ],
        );
        assert_eq!((count(&h, "copy.ts"), count(&h, "src.ts")), (1, 1));
    }

    #[test]
    fn merge_follows_both_parents_and_shared_ancestor_counts_once() {
        let graph = [
            commit("m", 400, &["l", "r"]),
            commit("l", 300, &["base"]),
            commit("r", 200, &["base"]),
            commit("base", 100, &[]),
        ];
        let h = run(
            &graph,
            "m",
            1,
            &["f.ts"],
            vec![
                (
                    (Some("l"), "m"),
                    vec![change(Kind::Modified, "r1", "m1", "f.ts")],
                ),
                (
                    (Some("r"), "m"),
                    vec![change(Kind::Modified, "l1", "m1", "f.ts")],
                ),
                (
                    (Some("base"), "l"),
                    vec![change(Kind::Modified, "b0", "l1", "f.ts")],
                ),
                // Гілка r перейменувала файл: старе ім'я простежується окремо.
                (
                    (Some("base"), "r"),
                    vec![change(renamed("g.ts"), "b0", "r1", "f.ts")],
                ),
                (
                    (None, "base"),
                    vec![
                        change(Kind::Added, Z, "b0", "f.ts"),
                        change(Kind::Added, Z, "b0", "g.ts"),
                    ],
                ),
            ],
        );
        // l і r по одній зміні; base створила файл під обома іменами — один внесок.
        assert_eq!(count(&h, "f.ts"), 3);
        assert_eq!(h.window.commits, 3);
    }

    #[test]
    fn missing_parent_in_graph_is_an_error() {
        let graph = [commit("b", 2, &["a"])];
        assert!(Plan::new(&graph, "b", 1).is_err());
    }

    #[test]
    fn diff_failure_is_propagated() {
        let graph = [commit("a", 2, &[])];
        let plan = Plan::new(&graph, "a", 1).unwrap();
        let r = trace(
            &graph,
            &plan,
            &[b"f.ts".to_vec()],
            |_, _| Err("boom".into()),
        );
        assert_eq!(r.unwrap_err(), "boom");
    }
}
