//! Відбір і читання локальних файлів за політикою викликача для аналізу без Git: відбирає за іменем і типом запису,
//! впорядковує ключі й читає вміст окремо. Метрик не рахує.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::complexity_report::FileInput;
use crate::git_tree::ReadError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    File,
    Directory,
}

/// Кількості унікальних файлів відомого коду без підтримки за суфіксом; ключі в байтовому порядку.
pub type Skipped = BTreeMap<&'static str, u64>;

/// Обидві карти пропусків вибірки: непідтримуваний код і код, виключений як згенерований чи
/// мініфікований. Разом із картою зберігаються відомі виключені ключі: `coverage` має відрізняти
/// їх від невідомих шляхів LCOV.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Skips {
    pub unsupported: Skipped,
    pub generated: Skipped,
    /// Усі відомі виключені ключі в байтовому порядку, зокрема тестові ключі `--tests`, які в
    /// кількості не входять.
    pub generated_keys: Vec<Vec<u8>>,
}

impl Skips {
    /// Рахує виключений ключ один раз за кінцевим суфіксом коду.
    pub fn add_generated(&mut self, key: &[u8]) {
        if let Some(suffix) = crate::source_kind::code_suffix(key) {
            *self.generated.entry(suffix).or_insert(0) += 1;
        }
        self.generated_keys.push(key.to_vec());
    }

    /// Запам'ятовує виключений ключ без обліку в кількостях (тестовий ключ `--tests`): `Matcher`
    /// має бачити його як власника блока, хоча в `scope.skipped` він не потрапляє.
    pub fn add_generated_uncounted(&mut self, key: &[u8]) {
        self.generated_keys.push(key.to_vec());
    }

    fn sort_keys(&mut self) {
        self.generated_keys.sort();
    }
}

/// Діагностика явно запитаного виключеного файла: шлях, причина, суфікс і кількість 1.
pub fn explicit_generated_error(
    shown: &str,
    key: &[u8],
    reason: crate::generated::Reason,
) -> String {
    let suffix = crate::source_kind::code_suffix(key).unwrap_or("");
    format!(
        "{shown}: файл виключено з аналізу ({}): {suffix} 1",
        reason.describe()
    )
}

/// Відсікає виключені за вмістом файли від прочитаних; помилки читання лишаються при своїх ключах.
/// Ключі з `not_counted` не додаються до обліку.
pub fn exclude_generated(
    files: Vec<FileInput>,
    skips: &mut Skips,
    not_counted: &dyn Fn(&[u8]) -> bool,
) -> Vec<FileInput> {
    let kept = files
        .into_iter()
        .filter(|f| {
            let excluded = f
                .content
                .as_ref()
                .is_ok_and(|bytes| crate::generated::classify(&f.path, bytes).is_some());
            if excluded {
                if not_counted(&f.path) {
                    skips.add_generated_uncounted(&f.path);
                } else {
                    skips.add_generated(&f.path);
                }
            }
            !excluded
        })
        .collect();
    skips.sort_keys();
    kept
}

/// Підсумок пропусків у вигляді `.py 2, .sh 1`; порожній для відсутніх пропусків.
pub fn skipped_pairs(skipped: &Skipped) -> String {
    skipped
        .iter()
        .map(|(suffix, count)| format!("{suffix} {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Результат відбору без читання вмісту.
#[derive(Debug, PartialEq, Eq)]
pub struct Selection {
    pub kind: InputKind,
    pub selected: Vec<Selected>,
    pub skips: Skips,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Selected {
    /// Шлях відносно кореня з роздільником `/` у байтах; для кореня-файла це його ім'я (для
    /// символьного посилання — ім'я самого посилання).
    pub key: Vec<u8>,
    /// Шлях, за яким файл читається з диска.
    pub disk: PathBuf,
}

/// Політика відбору викликача: суфікси файлів (з урахуванням регістру) і теки, які пропускаються
/// лише коли вкладені; на явний корінь ці пропуски не діють.
pub struct Policy {
    /// Чи брати всі суфікси TypeScript зі спільного переліку `source_kind::TS_SUFFIXES`.
    pub typescript: bool,
    /// Чи брати також усі режими JavaScript і модульного TypeScript (`TS_JS_SUFFIXES`).
    pub js_family: bool,
    /// Додаткові суфікси поза TypeScript.
    pub extra_suffixes: &'static [&'static [u8]],
    pub skip_nested_dirs: &'static [&'static str],
    /// Теки, вкладені нащадки яких пропускаються лише для файлів `.rs`.
    pub rust_skip_nested_dirs: &'static [&'static str],
}

pub const METRICS: Policy = Policy {
    typescript: true,
    js_family: false,
    extra_suffixes: &[],
    skip_nested_dirs: &[],
    rust_skip_nested_dirs: &[],
};

pub const LOC: Policy = Policy {
    extra_suffixes: &[b".rs"],
    rust_skip_nested_dirs: &["target"],
    ..METRICS
};

/// Політика `complexity`: як `LOC`, але з усім сімейством JS/TS.
pub const COMPLEXITY: Policy = Policy {
    js_family: true,
    ..LOC
};

/// Політика `check`: суфікси мов, які підтримують правила (сімейство JS/TS і `.rs`), вкладені
/// теки `target` пропускаються.
pub const CHECK: Policy = Policy {
    typescript: true,
    js_family: true,
    extra_suffixes: &[b".rs"],
    skip_nested_dirs: &["target"],
    rust_skip_nested_dirs: &[],
};

impl Policy {
    pub fn accepts(&self, key: &[u8]) -> bool {
        (self.typescript
            && crate::source_kind::connected_language_of(key)
                == Some(crate::source_kind::Lang::TypeScript))
            || (self.js_family
                && crate::source_kind::language_of(key)
                    .is_some_and(|l| l != crate::source_kind::Lang::Rust))
            || self.extra_suffixes.iter().any(|s| key.ends_with(s))
    }

    /// Файл `.rs` під вкладеною текою з `rust_skip_nested_dirs` (за цілими компонентами ключа).
    pub(crate) fn rust_excluded(&self, key: &[u8]) -> bool {
        if !key.ends_with(b".rs") {
            return false;
        }
        let mut parts = key.split(|b| *b == b'/');
        let _file = parts.next_back();
        parts.any(|dir| {
            self.rust_skip_nested_dirs
                .iter()
                .any(|x| x.as_bytes() == dir)
        })
    }

    fn skips_dir(&self, name: &[u8]) -> bool {
        EXCLUDED.iter().any(|x| x.as_bytes() == name)
            || self.skip_nested_dirs.iter().any(|x| x.as_bytes() == name)
    }

    /// Відбір кореневого ключа (`a/b.ts`): суфікс і жодної виключеної теки серед цілих компонентів
    /// шляху. Збігається з обходом `select` для вкладених файлів.
    pub fn selects_key(&self, key: &[u8]) -> bool {
        self.accepts(key) && self.dirs_allowed(key)
    }

    /// Виключення шляху без урахування суфікса: `.rs` під вкладеним `target` політики та вкладені
    /// теки, які обхід пропускає. Потрібне, щоб рахувати пропуски в тій самій вибірці, що й `selects_key`.
    pub fn dirs_allowed(&self, key: &[u8]) -> bool {
        let mut parts = key.split(|b| *b == b'/');
        let _file = parts.next_back();
        !self.rust_excluded(key) && !parts.any(|dir| self.skips_dir(dir))
    }

    fn describe(&self) -> String {
        let mut list: Vec<String> = Vec::new();
        if self.typescript {
            let suffixes: &[&str] = if self.js_family {
                &crate::source_kind::TS_JS_SUFFIXES
            } else {
                &crate::source_kind::TS_SUFFIXES
            };
            list.extend(suffixes.iter().map(|s| s.to_string()));
        }
        list.extend(
            self.extra_suffixes
                .iter()
                .map(|s| String::from_utf8_lossy(s).into_owned()),
        );
        list.join(", ")
    }
}

/// Імена, які обхід пропускає на будь-якій глибині; на сам корінь це не поширюється.
const EXCLUDED: [&str; 2] = [".git", "node_modules"];

#[cfg(unix)]
pub fn os_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    std::os::unix::ffi::OsStrExt::as_bytes(s).to_vec()
}

#[cfg(not(unix))]
pub fn os_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    s.to_string_lossy().into_owned().into_bytes()
}

#[cfg(unix)]
pub fn path_from_bytes(b: &[u8]) -> PathBuf {
    PathBuf::from(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(b))
}

#[cfg(not(unix))]
pub fn path_from_bytes(b: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(b).into_owned())
}

/// Чи кореневий ключ на диску є звичайним файлом поза межами посилань і вкладених репозиторіїв.
/// Перевіряються всі теки-предки: посилання або тека з власним `.git` (підмодуль чи вкладений
/// репозиторій, зокрема з відстежуваними нащадками) виключають шлях. Вилучений із диска шлях —
/// `false`. Інша відмова `stat` не приховується: файл лишається кандидатом і дає помилку читання.
#[cfg(test)]
pub fn is_plain_file(root: &Path, key: &[u8]) -> bool {
    file_state(root, key) != FileState::No
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    /// Підтверджений звичайний файл поза посиланнями й вкладеними репозиторіями.
    Yes,
    /// Не звичайний файл, вилучений або прихований посиланням чи межею репозиторію.
    No,
    /// Метадані отримати не вдалося: підтримуваний кандидат лишається для діагностики читання,
    /// а непідтримуваний ключ не зараховується.
    Unknown,
}

/// Як `is_plain_file`, але розрізняє підтвердження й невизначену відмову метаданих.
pub fn file_state(root: &Path, key: &[u8]) -> FileState {
    let mut path = root.to_path_buf();
    let mut parts = key.split(|b| *b == b'/').peekable();
    while let Some(part) = parts.next() {
        path.push(path_from_bytes(part));
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return FileState::No,
            Err(_) => return FileState::Unknown,
        };
        if parts.peek().is_some() {
            if !meta.is_dir() || is_repository_dir(&path) {
                return FileState::No;
            }
        } else {
            return if meta.is_file() {
                FileState::Yes
            } else {
                FileState::No
            };
        }
    }
    FileState::No
}

/// Тека є межею репозиторію: має запис `.git` або сама є bare-репозиторієм. Збіг імен `HEAD`,
/// `objects/`, `refs/` лише добирає кандидата: звичайна фікстура з такою структурою всередині
/// робочого дерева не є межею, тож фактичну природу підтверджує сам Git.
fn is_repository_dir(dir: &Path) -> bool {
    if fs::symlink_metadata(dir.join(".git")).is_ok() {
        return true;
    }
    let looks_bare = fs::metadata(dir.join("HEAD")).is_ok_and(|m| m.is_file())
        && fs::metadata(dir.join("objects")).is_ok_and(|m| m.is_dir())
        && fs::metadata(dir.join("refs")).is_ok_and(|m| m.is_dir());
    looks_bare
        && std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["rev-parse", "--is-bare-repository"])
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .is_ok_and(|o| o.status.success() && o.stdout.trim_ascii() == b"true")
}

pub fn read_key(root: &Path, key: &[u8]) -> Result<Vec<u8>, String> {
    fs::read(root.join(path_from_bytes(key))).map_err(|e| format!("не вдалося прочитати: {e}"))
}

/// Повний відбір без читання вмісту. `Err` — фатальна відмова: повний перелік скласти неможливо.
///
/// Явно вказаний корінь розіменовується, тож символьне посилання на файл чи теку працює як ціль.
/// Під час обходу теки символьні посилання пропускаються, а записи `.git` і `node_modules` не
/// беруться до уваги. Відбираються звичайні файли з суфіксом із політики, зокрема `.d.ts` і `.test.ts`.
/// Результат відсортований за байтами повного ключа, а не за компонентами шляху: `a.b/y.ts` <
/// `a.ts` < `a/z.ts`. Корінь-файл без дозволеного суфікса також дає `Err`.
pub fn select(root: &Path, policy: &Policy) -> Result<Selection, String> {
    select_excluding(root, policy, &|_| false)
}

/// Як `select`, але ключі, для яких `not_counted` істинне, не потрапляють до кількостей пропусків
/// (тестові ключі `coverage --tests`). Підтримувані записи фільтр не зачіпає.
pub fn select_excluding(
    root: &Path,
    policy: &Policy,
    not_counted: &dyn Fn(&[u8]) -> bool,
) -> Result<Selection, String> {
    let meta = fs::metadata(root).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("{}: шлях не існує", root.display())
        } else {
            format!("не вдалося визначити тип {}: {e}", root.display())
        }
    })?;
    if meta.is_file() {
        let name = root
            .file_name()
            .ok_or_else(|| format!("{}: немає імені файла", root.display()))?;
        let key = os_bytes(name);
        if !policy.accepts(&key) {
            // Явний файл поза підтримкою не вгадується за вмістом: відомий код має суфікс і кількість 1.
            return Err(match crate::source_kind::code_suffix(&key) {
                Some(suffix) => format!(
                    "{}: файл коду без підтримки цією командою: {suffix} 1",
                    root.display()
                ),
                None => format!(
                    "{}: підтримуються лише суфікси {}",
                    root.display(),
                    policy.describe()
                ),
            });
        }
        if crate::generated::by_name(&key) {
            return Err(explicit_generated_error(
                &root.display().to_string(),
                &key,
                crate::generated::Reason::Name,
            ));
        }
        return Ok(Selection {
            kind: InputKind::File,
            selected: vec![Selected {
                key,
                disk: root.to_path_buf(),
            }],
            skips: Skips::default(),
        });
    }
    if !meta.is_dir() {
        return Err(format!("{}: не звичайний файл і не тека", root.display()));
    }
    let mut found = Vec::new();
    let mut skips = Skips::default();
    let mut stack = vec![(root.to_path_buf(), Vec::<u8>::new())];
    while let Some((dir, prefix)) = stack.pop() {
        let entries = fs::read_dir(&dir)
            .map_err(|e| format!("не вдалося перелічити {}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("помилка переліку {}: {e}", dir.display()))?;
            let name = entry.file_name();
            if EXCLUDED.iter().any(|x| name == *x) {
                continue;
            }
            let ty = entry
                .file_type()
                .map_err(|e| format!("не вдалося визначити тип {}: {e}", entry.path().display()))?;
            let mut key = prefix.clone();
            key.extend(os_bytes(&name));
            if ty.is_dir() {
                if policy.skips_dir(&os_bytes(&name)) {
                    continue;
                }
                key.push(b'/');
                stack.push((entry.path(), key));
            } else if ty.is_file() && !policy.rust_excluded(&key) {
                if policy.accepts(&key) {
                    if crate::generated::by_name(&key) {
                        // Ознака імені достатня без читання вмісту.
                        if not_counted(&key) {
                            skips.add_generated_uncounted(&key);
                        } else {
                            skips.add_generated(&key);
                        }
                    } else {
                        found.push(Selected {
                            key,
                            disk: entry.path(),
                        });
                    }
                } else if let Some(suffix) =
                    crate::source_kind::code_suffix(&key).filter(|_| !not_counted(&key))
                {
                    // Лише імена й тип запису: вміст непідтримуваного файла не читається.
                    *skips.unsupported.entry(suffix).or_insert(0) += 1;
                }
            }
        }
    }
    found.sort_by(|a, b| a.key.cmp(&b.key));
    skips.sort_keys();
    Ok(Selection {
        kind: InputKind::Directory,
        selected: found,
        skips,
    })
}

/// Відбирає й читає файли; відмова читання зберігається при ключі свого файла.
pub fn collect(root: &Path, policy: &Policy) -> Result<(InputKind, Vec<FileInput>, Skips), String> {
    collect_excluding(root, policy, &|_| false)
}

/// Як `collect` із фільтром обліку пропусків з `select_excluding`.
pub fn collect_excluding(
    root: &Path,
    policy: &Policy,
    not_counted: &dyn Fn(&[u8]) -> bool,
) -> Result<(InputKind, Vec<FileInput>, Skips), String> {
    let Selection {
        kind,
        selected,
        mut skips,
    } = select_excluding(root, policy, not_counted)?;
    let files: Vec<FileInput> = selected
        .into_iter()
        .map(|s| FileInput {
            path: s.key,
            content: fs::read(&s.disk).map_err(|_| ReadError),
        })
        .collect();
    if kind == InputKind::File
        && let [file] = files.as_slice()
        && let Ok(bytes) = &file.content
        && let Some(reason) = crate::generated::classify(&file.path, bytes)
    {
        return Err(explicit_generated_error(
            &root.display().to_string(),
            &file.path,
            reason,
        ));
    }
    let files = exclude_generated(files, &mut skips, not_counted);
    Ok((kind, files, skips))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("osavul-lt-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn touch(root: &Path, rel: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"function f() {}\n").unwrap();
    }

    fn keys(root: &Path) -> Vec<String> {
        keys_with(root, &METRICS)
    }

    fn keys_with(root: &Path, policy: &Policy) -> Vec<String> {
        select(root, policy)
            .unwrap()
            .selected
            .into_iter()
            .map(|s| String::from_utf8(s.key).unwrap())
            .collect()
    }

    // Виявляє облік тестових ключів серед пропусків і втрату підтримуваних записів через фільтр.
    #[test]
    fn excluded_keys_are_not_counted_as_skipped() {
        let root = tree("not-counted");
        for rel in ["a.py", "t/b.py", "t/c.go", "tt/d.py", "t/e.ts"] {
            touch(&root, rel);
        }
        let in_t = |k: &[u8]| k.starts_with(b"t/");
        let sel = select_excluding(&root, &LOC, &in_t).unwrap();
        assert_eq!(
            sel.skips.unsupported.into_iter().collect::<Vec<_>>(),
            [(".py", 2)]
        );
        assert_eq!(sel.selected.len(), 1);
    }

    // Виявляє зміну порядку (за порядком обходу чи за компонентами шляху) та потрапляння
    // виключених тек, тек із суфіксом `.ts` або інших суфіксів у відбір.
    #[test]
    fn selects_sorted_by_whole_path_bytes_and_skips_excluded() {
        let root = tree("matrix");
        for rel in [
            "b.ts",
            "a.ts",
            "a/z.ts",
            "a.b/y.ts",
            "src/x.test.ts",
            "types.d.ts",
            "ign/ored.ts",
            "deep/.git/h.ts",
            "deep/node_modules/n.ts",
            ".git/g.ts",
            "node_modules/m.ts",
            "U.TS",
            "c.tsx",
            "d.mts",
            "real/inner.ts",
            "target/a.ts",
            "x.rs",
            "target/b.rs",
            "deep/target/c.rs",
            "X.RS",
        ] {
            touch(&root, rel);
        }
        fs::create_dir(root.join("dir.ts")).unwrap();
        // "a.b/y.ts" < "a.ts" < "a/z.ts" за байтами повних шляхів ('.' < '/').
        assert_eq!(
            keys(&root),
            [
                "a.b/y.ts",
                "a.ts",
                "a/z.ts",
                "b.ts",
                "c.tsx",
                "ign/ored.ts",
                "real/inner.ts",
                "src/x.test.ts",
                "target/a.ts",
                "types.d.ts"
            ]
        );
        assert_eq!(
            keys_with(&root, &CHECK),
            [
                "a.b/y.ts",
                "a.ts",
                "a/z.ts",
                "b.ts",
                "c.tsx",
                "d.mts",
                "ign/ored.ts",
                "real/inner.ts",
                "src/x.test.ts",
                "types.d.ts",
                "x.rs"
            ]
        );
        assert_eq!(
            keys_with(&root, &LOC),
            [
                "a.b/y.ts",
                "a.ts",
                "a/z.ts",
                "b.ts",
                "c.tsx",
                "ign/ored.ts",
                "real/inner.ts",
                "src/x.test.ts",
                "target/a.ts",
                "types.d.ts",
                "x.rs"
            ]
        );
        // Явний корінь `target` не пропускається, його вкладений `target` знову виключає Rust.
        touch(&root, "target/target/d.rs");
        touch(&root, "target/target/e.ts");
        assert_eq!(
            keys_with(&root.join("target"), &LOC),
            ["a.ts", "b.rs", "target/e.ts"]
        );
        assert_eq!(
            keys_with(&root.join("target"), &METRICS),
            ["a.ts", "target/e.ts"]
        );
        // Явний корінь `target` не пропускається.
        assert_eq!(keys_with(&root.join("target"), &CHECK), ["a.ts", "b.rs"]);
    }

    // Фізичні посилання потребують POSIX API (на Windows їх створення може вимагати прав).
    #[cfg(unix)]
    #[test]
    fn internal_symlinks_are_skipped() {
        use std::os::unix::fs::symlink;
        let root = tree("links");
        touch(&root, "a.ts");
        touch(&root, "real/inner.ts");
        symlink("a.ts", root.join("link.ts")).unwrap();
        symlink("real", root.join("linkdir")).unwrap();
        assert_eq!(keys(&root), ["a.ts", "real/inner.ts"]);
    }

    #[cfg(unix)]
    // Виявляє втрату розіменування кореня або підміну ключа іменем цілі замість імені посилання.
    #[test]
    fn root_symlinks_are_dereferenced_and_named_by_link() {
        use std::os::unix::fs::symlink;
        let root = tree("rootlink");
        touch(&root, "real/a.ts");
        touch(&root, "plain.txt");
        symlink("real", root.join("dirlink")).unwrap();
        symlink("plain.txt", root.join("bad.ts")).unwrap();
        symlink("real/a.ts", root.join("alias.ts")).unwrap();
        symlink("real/a.ts", root.join("alias.txt")).unwrap();
        assert_eq!(keys(&root.join("dirlink")), ["a.ts"]);
        let Selection {
            kind,
            selected: sel,
            ..
        } = select(&root.join("alias.ts"), &METRICS).unwrap();
        assert_eq!(
            (kind, sel[0].key.as_slice()),
            (InputKind::File, &b"alias.ts"[..])
        );
        assert!(select(&root.join("alias.txt"), &METRICS).is_err());
        assert_eq!(keys(&root.join("bad.ts")), ["bad.ts"]);
    }

    // Виявляє розбіжність відбору ключів з обходом: цілі компоненти, різна глибина, роль `target`.
    #[test]
    fn key_selection_uses_whole_directory_components() {
        let both = [(&CHECK, true), (&METRICS, false)];
        let sel = |p: &Policy, k: &str| p.selects_key(k.as_bytes());
        for (policy, _) in both {
            assert!(sel(policy, "a.ts") && sel(policy, "types.d.ts"));
            assert!(sel(policy, "my.git/a.ts") && sel(policy, "node_modules2/a.ts"));
            assert!(sel(policy, "x/.github/a.ts"));
            for k in [
                ".git/a.ts",
                "x/.git/a.ts",
                "node_modules/a.ts",
                "a/node_modules/b/c.ts",
            ] {
                assert!(!sel(policy, k), "{k}");
            }
            assert!(!sel(policy, "A.TS") && !sel(policy, "a.TSX"));
        }
        // `check` бере все сімейство JS/TS, а політика, що не підключає його, — ні.
        assert!(sel(&CHECK, "a.mts") && sel(&CHECK, "x/a.jsx") && !sel(&METRICS, "a.mts"));
        assert!(sel(&CHECK, "a.tsx") && sel(&CHECK, "x/a.tsx") && sel(&METRICS, "a.tsx"));
        assert!(sel(&CHECK, "x.rs") && !sel(&METRICS, "x.rs"));
        assert!(!sel(&CHECK, "target/a.ts") && !sel(&CHECK, "deep/target/b.rs"));
        assert!(sel(&METRICS, "target/a.ts") && sel(&METRICS, "deep/target/a.ts"));
        assert!(sel(&CHECK, "target.rs") && sel(&CHECK, "mytarget/a.ts"));
        assert!(sel(&LOC, "x.rs") && sel(&LOC, "mytarget/a.rs") && sel(&LOC, "target/a.tsx"));
        assert!(!sel(&LOC, "target/a.rs") && !sel(&LOC, "a/target/b/c.rs") && !sel(&LOC, "A.RS"));
    }

    #[test]
    fn plain_file_check_covers_missing_nested_repositories_and_directories() {
        let root = tree("plain");
        touch(&root, "a.ts");
        touch(&root, "nested/inner.ts");
        fs::create_dir_all(root.join("nested/.git")).unwrap();
        fs::create_dir(root.join("dir.ts")).unwrap();
        assert!(is_plain_file(&root, b"a.ts"));
        assert!(!is_plain_file(&root, b"gone.ts"));
        assert!(!is_plain_file(&root, b"nested/inner.ts"));
        assert!(!is_plain_file(&root, b"dir.ts"));
        assert!(!is_plain_file(&root, b"a.ts/x.ts"));
    }

    #[cfg(unix)]
    #[test]
    fn plain_file_check_rejects_links_and_link_ancestors() {
        use std::os::unix::fs::symlink;
        let root = tree("plain-links");
        touch(&root, "real/inner.ts");
        symlink("real/inner.ts", root.join("link.ts")).unwrap();
        symlink("real", root.join("linkdir")).unwrap();
        assert!(is_plain_file(&root, b"real/inner.ts"));
        assert!(!is_plain_file(&root, b"link.ts"));
        assert!(!is_plain_file(&root, b"linkdir/inner.ts"));
    }

    #[test]
    fn missing_root_is_fatal_for_every_policy() {
        let root = tree("missing");
        for policy in [&METRICS, &CHECK, &LOC] {
            assert!(select(&root.join("none.ts"), policy).is_err());
        }
    }

    fn skipped_of(root: &Path, policy: &Policy) -> Vec<(&'static str, u64)> {
        select(root, policy)
            .unwrap()
            .skips
            .unsupported
            .into_iter()
            .collect()
    }

    // Виявляє облік виключених політикою шляхів, підтримуваних файлів чи не-коду як пропусків,
    // втрату відмінності `target` між метриками й CHECK та порядок не за байтами суфікса.
    #[test]
    fn counts_unique_unsupported_code_after_policy_exclusions() {
        let root = tree("skips");
        for rel in [
            "a.py",
            "b/c.py",
            "target/a.py",
            "target/x.rs",
            "d.go",
            "e.sh",
            "E.PY",
            "n.txt",
            "node_modules/m.py",
            ".git/h.py",
            "deep/target/z.go",
            "ok.ts",
            "ok.rs",
            "t.tf.json",
            "k.hcl",
        ] {
            touch(&root, rel);
        }
        // Метрики: вкладений `target` виключає лише `.rs`; `.rs` не вважається пропуском.
        assert_eq!(
            skipped_of(&root, &LOC),
            [(".go", 2), (".py", 3), (".sh", 1)]
        );
        // CHECK виключає весь вкладений `target`.
        assert_eq!(
            skipped_of(&root, &CHECK),
            [(".go", 1), (".py", 2), (".sh", 1)]
        );
        // Явний корінь `target` не пропускається, а його вкладений `target` — так.
        assert_eq!(skipped_of(&root.join("target"), &CHECK), [(".py", 1)]);
        assert_eq!(skipped_of(&root.join("deep"), &LOC), [(".go", 1)]);
        assert_eq!(
            skipped_pairs(&select(&root, &CHECK).unwrap().skips.unsupported),
            ".go 1, .py 2, .sh 1"
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_counted_as_skipped_code() {
        use std::os::unix::fs::symlink;
        let root = tree("skip-links");
        touch(&root, "a.py");
        symlink("a.py", root.join("link.py")).unwrap();
        fs::create_dir(root.join("dir.py")).unwrap();
        assert_eq!(skipped_of(&root, &LOC), [(".py", 1)]);
    }

    #[test]
    fn explicit_unsupported_file_names_reason_suffix_and_count() {
        let root = tree("explicit-skip");
        touch(&root, "a.py");
        touch(&root, "a.txt");
        let err = |rel: &str| select(&root.join(rel), &LOC).unwrap_err();
        assert!(err("a.py").ends_with("a.py: файл коду без підтримки цією командою: .py 1"));
        assert!(err("a.txt").contains("підтримуються лише суфікси"));
        assert!(err("none.py").ends_with("none.py: шлях не існує"));
    }

    #[test]
    fn explicit_file_follows_policy_suffixes() {
        let root = tree("explicit");
        touch(&root, "a.txt");
        touch(&root, "r.rs");
        touch(&root, "target/t.rs");
        for policy in [&METRICS, &CHECK] {
            assert!(select(&root.join("a.txt"), policy).is_err());
        }
        assert!(select(&root.join("r.rs"), &METRICS).is_err());
        for (rel, policy) in [("r.rs", &CHECK), ("r.rs", &LOC), ("target/t.rs", &LOC)] {
            let Selection { kind, selected, .. } = select(&root.join(rel), policy).unwrap();
            assert_eq!(kind, InputKind::File, "{rel}");
            let name = rel.rsplit('/').next().unwrap();
            assert_eq!(selected.len(), 1, "{rel}");
            assert_eq!(selected[0].key, name.as_bytes(), "{rel}");
        }
    }

    /// Політика, що приймає нові суфікси до підключення їхніх вимірів: перевіряє відбір, а не
    /// готовність команд.
    const FAMILY: Policy = Policy {
        typescript: false,
        js_family: false,
        extra_suffixes: &[b".js", b".mts", b".ts"],
        skip_nested_dirs: &[],
        rust_skip_nested_dirs: &[],
    };

    fn write(root: &Path, rel: &str, content: &[u8]) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    // Виявляє читання вмісту для ознаки імені, облік старих суфіксів і подвоєння ключів.
    #[test]
    fn name_exclusion_is_counted_once_and_needs_no_content() {
        let root = tree("gen-name");
        for rel in [
            "a.min.js",
            "b/c.generated.mts",
            "ok.js",
            "old.min.ts",
            "x.min.umd.js",
        ] {
            touch(&root, rel);
        }
        let sel = select(&root, &FAMILY).unwrap();
        let keys: Vec<&[u8]> = sel.selected.iter().map(|s| s.key.as_slice()).collect();
        assert_eq!(keys, [&b"ok.js"[..], b"old.min.ts", b"x.min.umd.js"]);
        assert_eq!(
            sel.skips.generated.into_iter().collect::<Vec<_>>(),
            [(".js", 1), (".mts", 1)]
        );
        assert_eq!(
            sel.skips.generated_keys,
            [b"a.min.js".to_vec(), b"b/c.generated.mts".to_vec()]
        );
        assert!(sel.skips.unsupported.is_empty());
    }

    #[test]
    fn name_exclusion_does_not_touch_unsupported_or_tests_filtered_keys() {
        let root = tree("gen-not-counted");
        for rel in ["t/a.min.js", "b.min.js", "c.min.py"] {
            touch(&root, rel);
        }
        let in_t = |k: &[u8]| k.starts_with(b"t/");
        let sel = select_excluding(&root, &FAMILY, &in_t).unwrap();
        assert_eq!(
            sel.skips.generated_keys,
            [b"b.min.js".to_vec(), b"t/a.min.js".to_vec()]
        );
        assert_eq!(
            sel.skips.generated.into_iter().collect::<Vec<_>>(),
            [(".js", 1)]
        );
        // Політика без нових суфіксів відносить їх до непідтримуваних, а не до виключених.
        let sel = select(&root, &LOC).unwrap();
        assert!(sel.skips.generated.is_empty());
        assert_eq!(
            sel.skips.unsupported.into_iter().collect::<Vec<_>>(),
            [(".js", 2), (".py", 1)]
        );
    }

    #[test]
    fn content_exclusion_keeps_read_failures_and_counts_unique_keys() {
        let root = tree("gen-content");
        write(&root, "a.js", b"// @generated\nfunction f() {}\n");
        write(&root, "b.js", b"function f() {}\n");
        write(
            &root,
            "c.mts",
            b"/* Code generated by x. DO NOT EDIT. */\nexport {};\n",
        );
        write(&root, "d.ts", b"// @generated\nexport {};\n");
        let (kind, files, skips) = collect(&root, &FAMILY).unwrap();
        assert_eq!(kind, InputKind::Directory);
        let kept: Vec<&[u8]> = files.iter().map(|f| f.path.as_slice()).collect();
        // Старі суфікси зі вступним маркером аналізуються за попередніми правилами.
        assert_eq!(kept, [&b"b.js"[..], b"d.ts"]);
        assert_eq!(
            skips.generated.into_iter().collect::<Vec<_>>(),
            [(".js", 1), (".mts", 1)]
        );
        assert_eq!(skips.generated_keys, [b"a.js".to_vec(), b"c.mts".to_vec()]);
        // Помилка читання не є виключенням.
        let files = vec![FileInput {
            path: b"e.js".to_vec(),
            content: Err(ReadError),
        }];
        let mut skips = Skips::default();
        let kept = exclude_generated(files, &mut skips, &|_| false);
        assert_eq!(kept.len(), 1);
        assert_eq!(skips, Skips::default());
    }

    #[test]
    fn explicit_excluded_file_is_refused_with_reason_suffix_and_count() {
        let root = tree("gen-explicit");
        write(&root, "a.min.js", b"x");
        write(&root, "b.js", b"// @generated\n");
        let by_name = select(&root.join("a.min.js"), &FAMILY).unwrap_err();
        assert!(by_name.ends_with(
            "a.min.js: файл виключено з аналізу (компонент імені .min або .generated): .js 1"
        ));
        let by_content = collect(&root.join("b.js"), &FAMILY).err().unwrap();
        assert!(by_content.ends_with(
            "b.js: файл виключено з аналізу (вступний маркер згенерованого коду): .js 1"
        ));
    }
}
