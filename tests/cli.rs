//! Інтеграційні тести командного інтерфейсу: запускають зібраний бінарник і читають лише код
//! виходу, `stdout` і `stderr`. Охороняють інваріанти «Знахідки»
//! (`docs/domain/entities/finding.md`, «Інваріанти») та звітів складності, покриття й дублювання
//! (`complexity-report.md`, `coverage-report.md`, `duplication-report.md`: «Стани й інваріанти»;
//! для покриття ще «Межа перевірки»). Гарантії: код 0 — повний звіт чи відсутність знахідок, 1 —
//! неповний звіт чи знахідки, 2 — помилка аргументів, джерела чи Git з порожнім `stdout` і
//! діагностикою в `stderr` (для `test-evidence` код 0 і за неповних спостережень; при відмові запису
//! частину `stdout` уже могло бути передано); байтова повторюваність виводу; збереження результатів решти файлів при
//! збої одного.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    run_in(None, args)
}

fn run_in(dir: Option<&std::path::Path>, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(args);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    cmd.output().expect("не вдалося запустити osavul")
}

fn assert_usage_error(args: &[&str]) {
    let out = run(args);
    assert_eq!(out.status.code(), Some(2), "аргументи: {args:?}");
    assert!(out.stdout.is_empty(), "stdout має бути порожнім: {args:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("osavul --help"), "stderr: {stderr:?}");
}

// Виявляє зникнення підтриманої форми виклику з довідки; редакційні фрази не є контрактом.
#[test]
fn help_lists_all_invocations() {
    let out = run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    for form in [
        "--help",
        "--version",
        "check <файл-або-тека>",
        "osavul complexity <ревізія>",
        "osavul complexity --path <файл-або-тека>",
        "osavul duplication <ревізія>",
        "osavul duplication --path <файл-або-тека>",
        "osavul coverage <ревізія> --lcov <файл>",
        "osavul coverage --path <тека> --lcov <файл>",
        "osavul gate <база> <ревізія>",
        "osavul gate <база> --path <тека>",
        "osavul functions <ревізія>",
        "osavul functions <ревізія> --file <шлях>",
        "osavul functions --path <файл-або-тека>",
        "osavul hotspots <ревізія> [--days <n>] [--limit <n>] [--changes-level <file|function>]",
        "osavul test-evidence <файл>",
    ] {
        assert!(text.contains(form), "у довідці немає форми {form:?}");
    }
    let metric = "--metric <cyclomatic|cognitive|loc>";
    assert_eq!(text.matches(metric).count(), 2, "форма {metric:?}");
}

#[test]
fn help_output_is_byte_identical_between_runs() {
    let first = run(&["--help"]);
    let second = run(&["--help"]);
    assert_eq!(first.status.code(), Some(0));
    assert!(first.stderr.is_empty());
    assert_eq!(first.stdout, second.stdout);
    // Еталон незалежний від константи HELP у коді й змінюється лише свідомо.
    assert_eq!(first.stdout, include_bytes!("fixtures/cli/help.txt"));
}

#[test]
fn version_prints_package_name_and_version() {
    let out = run(&["--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let expected = format!("{} {}\n", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
    assert_eq!(out.stdout, expected.as_bytes());
}

#[test]
fn no_arguments_is_usage_error() {
    assert_usage_error(&[]);
}

#[test]
fn check_without_path_is_usage_error() {
    assert_usage_error(&["check"]);
}

// Виявляє прийняття зайвих чи неправильно записаних аргументів замість коду 2.
#[test]
fn extra_argument_is_usage_error() {
    assert_usage_error(&["--version", "extra"]);
    assert_usage_error(&["check", "a.rs", "extra"]);
    assert_usage_error(&["complexity", "HEAD", "extra"]);
    assert_usage_error(&["complexity", "--path", "a.ts", "extra"]);
    assert_usage_error(&["complexity", "--path=a.ts", "a.ts"]);
    assert_usage_error(&["complexity", "a.ts", "--path"]);
}

#[test]
fn gate_argument_forms_are_validated() {
    assert_usage_error(&["gate"]);
    assert_usage_error(&["gate", "HEAD"]);
    assert_usage_error(&["gate", "a", "b", "c"]);
    assert_usage_error(&["gate", "HEAD", "--path"]);
    assert_usage_error(&["gate", "HEAD", "--path", "a", "b"]);
    let bad = invalid_text_arg("", "");
    let out = Command::new(env!("CARGO_BIN_EXE_osavul"))
        .args(["gate", "HEAD"])
        .arg(bad)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn functions_argument_forms_are_validated() {
    assert_usage_error(&["functions"]);
    assert_usage_error(&["functions", "HEAD", "--file"]);
    assert_usage_error(&["functions", "HEAD", "--path", "a.ts"]);
    assert_usage_error(&["functions", "HEAD", "--file", "a.ts", "extra"]);
    assert_usage_error(&["functions", "HEAD", "--metric", "loc"]);
    assert_usage_error(&["functions", "--path", "a.ts", "--file", "a.ts"]);
    assert_usage_error(&["functions", "--path", "a.ts", "extra"]);
    assert_usage_error(&["functions", "--file", "a.ts"]);
    assert_usage_error(&["functions", "--path=a.ts", "a.ts"]);
    let bad = invalid_text_arg("", "");
    for build in [
        |c: &mut Command, b: &std::ffi::OsString| {
            c.arg("functions").arg(b);
        },
        |c: &mut Command, b: &std::ffi::OsString| {
            c.args(["functions"]).arg(b).args(["--file", "a.ts"]);
        },
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        build(&mut cmd, &bad);
        let out = cmd.output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn complexity_without_revision_is_usage_error() {
    assert_usage_error(&["complexity"]);
}

#[test]
fn duplication_argument_forms_are_validated() {
    assert_usage_error(&["duplication"]);
    assert_usage_error(&["duplication", "HEAD", "--metric", "loc"]);
    assert_usage_error(&["duplication", "--path", "a.ts", "extra"]);
    assert_usage_error(&["duplication", "--path=a.ts", "a.ts"]);
    assert_usage_error(&["duplication", "a.ts", "--path"]);
    let bad = invalid_text_arg("", "");
    let out = Command::new(env!("CARGO_BIN_EXE_osavul"))
        .arg("duplication")
        .arg(bad)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

/// Текстовий аргумент, який не подається в UTF-8: невалідний байт на Unix, непарний сурогат на Windows.
/// Файл на диску для нього не потрібен.
#[cfg(unix)]
fn invalid_text_arg(prefix: &str, suffix: &str) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    let mut bytes = prefix.as_bytes().to_vec();
    bytes.push(0xff);
    bytes.extend_from_slice(suffix.as_bytes());
    std::ffi::OsString::from_vec(bytes)
}

#[cfg(windows)]
fn invalid_text_arg(prefix: &str, suffix: &str) -> std::ffi::OsString {
    use std::os::windows::ffi::OsStringExt;
    let mut units: Vec<u16> = prefix.encode_utf16().collect();
    units.push(0xD800);
    units.extend(suffix.encode_utf16());
    std::ffi::OsString::from_wide(&units)
}

fn temp_file(name: &str, content: &[u8]) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("check-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, content).unwrap();
    path
}

/// Повертає (код, stdout) і перевіряє порожній stderr для кодів 0 та 1.
const MSG: &str = "тест порожній: напишіть перевірку в тілі тесту або видаліть його";

fn check_src(name: &str, src: &str) -> (i32, String) {
    let path = temp_file(name, src.as_bytes());
    let p = path.to_str().unwrap();
    let out = run(&["check", p]);
    let code = out.status.code().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    if code <= 1 {
        assert!(out.stderr.is_empty());
    }
    (code, stdout.replace(p, "P"))
}

fn assert_check_error(args: &[&str]) {
    let out = run(args);
    assert_eq!(out.status.code(), Some(2), "{args:?}");
    assert!(out.stdout.is_empty(), "stdout має бути порожнім: {args:?}");
    assert!(!out.stderr.is_empty(), "потрібна діагностика: {args:?}");
}

// Виявляє хибні спрацювання чи пропуски правила на корпусі та відмінність двох запусків.
#[test]
fn corpus_matches_expected_tsv() {
    let dir = "tests/fixtures/empty-test";
    let tsv = fs::read_to_string(format!("{dir}/expected.tsv")).unwrap();
    let mut rows = tsv.lines();
    assert_eq!(rows.next(), Some("path\tpair\tlines"));
    let mut count = 0;
    for row in rows {
        let f: Vec<&str> = row.split('\t').collect();
        let path = format!("{dir}/{}", f[0]);
        let (code, expected) = match f[2] {
            "[]" => (0, String::new()),
            l => (
                1,
                format!("{path}:{}: empty-test: {MSG}\n", &l[1..l.len() - 1]),
            ),
        };
        let first = run(&["check", &path]);
        let second = run(&["check", &path]);
        for out in [&first, &second] {
            assert_eq!(out.status.code(), Some(code), "{path}");
            assert_eq!(out.stdout, expected.as_bytes(), "{path}");
            assert!(out.stderr.is_empty(), "{path}");
        }
        count += 1;
    }
    assert_eq!(count, 10);
}

#[test]
fn explicit_file_with_foreign_suffix_is_error() {
    let foreign = temp_file("foreign.txt", b"#[test]\nfn a() {}\n");
    assert_check_error(&["check", foreign.to_str().unwrap()]);
}

// Виявляє зміну порядку знахідок або номера рядка `fn` при CRLF і багаторядковому атрибуті.
#[test]
fn two_findings_in_order_with_crlf_and_multiline_attribute() {
    let src = "// c\r\n#[test]\r\nfn a() {}\r\n\r\n#[\r\n  test\r\n]\r\n/* x\r\n*/ pub(crate)\r\nfn b() { /* a /* nested */ b */ // t\r\n}\r\n";
    let path = temp_file("any_name.rs", src.as_bytes());
    // Робочий каталог — тимчасовий, тож тест не залежить від розміщення CARGO_TARGET_DIR.
    let p = format!("./{}", path.file_name().unwrap().to_str().unwrap());
    let out = run_in(path.parent(), &["check", &p]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        out.stdout,
        format!("{p}:3: empty-test: {MSG}\n{p}:10: empty-test: {MSG}\n").as_bytes()
    );
    assert!(out.stderr.is_empty());
}

// Виявляє зсув номерів рядків через BOM або shebang.
#[test]
fn bom_and_shebang_keep_physical_lines() {
    let (code, out) = check_src("bom.rs", "\u{feff}#!/usr/bin/env x\n#[test]\nfn a() {}\n");
    assert_eq!(
        (code, out.as_str()),
        (
            1,
            "P:3: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n"
        )
    );
}

#[test]
fn embedded_modules_count_but_other_items_do_not() {
    let src = "mod m {\n    #[test] pub(crate) fn a() {}\n}\n#[cfg(test)]\nmod t {\n    #[test]\n    fn b() {}\n}\n\
        #[test] async fn c() {}\n#[test] const fn d() {}\n#[test] unsafe fn e() {}\n#[test] extern \"C\" fn f() {}\n\
        struct S;\nimpl S { #[test] fn g() {} }\nfn h() { #[test] fn i() {} }\n";
    let (code, out) = check_src("mods.rs", src);
    assert_eq!(
        (code, out.as_str()),
        (
            1,
            "P:2: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\nP:7: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n"
        )
    );
}

#[test]
fn lookalikes_in_literals_comments_and_macros_do_not_match() {
    let src = r####"
const A: &str = "#[test] fn a() {}";
const B: &str = r#"#[test] fn b() {}"#;
const C: &[u8] = br##"#[test] fn c() {}"##;
// #[test] fn d() {}
/* #[test] fn e() {} /* #[test] fn f() {} */ */
macro_rules! m { () => { #[test] fn g() {} }; }
m! { #[test] fn h() {} }
m!(#[test] fn i() {});
fn lt<'a>(_: &'a str) -> char { '{' }
"####;
    assert_eq!(check_src("lookalike.rs", src), (0, String::new()));
}

#[test]
fn extra_attributes_and_non_empty_bodies_do_not_match() {
    for item in [
        "#[test]\n#[ignore]\nfn a() {}",
        "#[test]\n#[should_panic]\nfn a() {}",
        "#[cfg(test)]\n#[test]\nfn a() {}",
        "/// doc\n#[test]\nfn a() {}",
        "#[test]\n#[test]\nfn a() {}",
        "#[test]\nfn a() { //! inner\n}",
        "#[test]\nfn a() { ; }",
        "#[test]\nfn a() { helper() }",
        "#[test]\nfn a() { assert!(true); }",
        "#[inline]\nfn a() {}",
        "fn helper() {}\n#[test]\nfn a() { helper(); }",
    ] {
        assert_eq!(check_src("attrs.rs", item), (0, String::new()), "{item}");
    }
}

#[test]
fn signature_macros_and_unicode_names_and_multiline_inner_attribute() {
    let cases = [
        ("#[test]\nfn a() -> unit! {} { helper() }", (0, "")),
        (
            "#[test]\nfn a() -> as_type! { () } {}",
            (
                1,
                "P:2: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n",
            ),
        ),
        (
            "#[test]\nfn a() -> ! {}",
            (
                1,
                "P:2: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n",
            ),
        ),
        (
            "mod परीक्षा {\n#[test]\nfn a() {}\n}",
            (
                1,
                "P:3: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n",
            ),
        ),
        (
            "#!\n[allow(dead_code)]\n#[test]\nfn a() {}\n",
            (
                1,
                "P:4: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n",
            ),
        ),
        (
            "#! /* c */\n// d\n[allow(dead_code)]\n#[test]\nfn a() {}\n",
            (
                1,
                "P:5: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n",
            ),
        ),
    ];
    for (src, (code, out)) in cases {
        assert_eq!(check_src("sig.rs", src), (code, out.to_string()), "{src}");
    }
}

// Виявляє часткову відповідь: помилка розбору після знахідки має давати код 2 без `stdout`.
#[test]
fn late_expression_error_leaves_no_partial_report() {
    let path = temp_file(
        "late.rs",
        b"#[test]\nfn a() {}\nfn b() { let x = (1 +); }\n",
    );
    assert_check_error(&["check", path.to_str().unwrap()]);
}

#[test]
fn external_module_and_unexpanded_macro_need_nothing_else() {
    let src =
        "mod missing;\ncompile_error!(\"no\");\nfn typed() -> u8 { \"x\" }\n#[test]\nfn a() {}\n";
    assert_eq!(
        check_src("ext.rs", src),
        (
            1,
            "P:5: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n"
                .into()
        )
    );
}

// Виявляє код виходу, відмінний від 2, коли файл відсутній або не є UTF-8.
#[test]
fn read_errors_exit_with_two() {
    assert_check_error(&["check", "tests/fixtures/no-such-file.rs"]);
    let path = temp_file("bad_utf8.rs", &[0xff, 0xfe, b'f']);
    assert_check_error(&["check", path.to_str().unwrap()]);
}

const FIXTURES: &str = "tests/fixtures/ts-cyclomatic";

fn isolate(cmd: &mut Command, home: &Path) {
    for (k, _) in std::env::vars_os() {
        if k.to_str().is_some_and(|k| k.starts_with("GIT_")) {
            cmd.env_remove(k);
        }
    }
    // Порожній файл замість `/dev/null`, якого на Windows немає.
    let empty_config = home.join("empty-gitconfig");
    fs::write(&empty_config, b"").unwrap();
    cmd.env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("GIT_CONFIG_GLOBAL", &empty_config)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z");
}

/// Тека, з якої справний Git не бачить репозиторію: пошук обмежено її батьком, а успадковані
/// `GIT_*` очищено. Без цього `target/` усередині робочого дерева Осавула підміняє «поза репозиторієм».
fn outside_dir(parent: &Path, home: &Path, name: &str) -> PathBuf {
    let dir = parent.join(name);
    fs::create_dir_all(&dir).unwrap();
    let mut cmd = outside_command("git", &dir, home);
    cmd.args(["rev-parse", "--git-dir"])
        .env("LC_ALL", "C")
        .env("LANG", "C");
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("не вдалося запустити git у {}: {e}", dir.display()));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && stderr.contains("not a git repository"),
        "передумова порушена: у {} виявлено репозиторій або інша помилка Git: {:?}, stdout {:?}, stderr {stderr}",
        dir.display(),
        out.status,
        String::from_utf8_lossy(&out.stdout)
    );
    dir
}

/// Команда для теки з [`outside_dir`] із тими самими умовами пошуку Git.
fn outside_command(program: impl AsRef<std::ffi::OsStr>, dir: &Path, home: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(dir);
    isolate(&mut cmd, home);
    cmd.env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap());
    cmd
}

struct Repo {
    root: PathBuf,
    home: PathBuf,
}

impl Repo {
    fn new(name: &str) -> Repo {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("cx-{}-{name}", std::process::id()));
        Repo::new_in(base)
    }

    fn new_in(base: PathBuf) -> Repo {
        let _ = fs::remove_dir_all(&base);
        let root = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&home).unwrap();
        let repo = Repo { root, home };
        repo.git(&["init", "-q", "-b", "main"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(&self.root);
        isolate(&mut cmd, &self.home);
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// Запускає Git із байтами в stdin (для шляхів, які не є UTF-8).
    fn git_stdin(&self, args: &[&str], input: &[u8]) -> String {
        use std::io::Write;
        use std::process::Stdio;
        let mut cmd = Command::new("git");
        cmd.args(args)
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        isolate(&mut cmd, &self.home);
        let mut child = cmd.spawn().unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn write(&self, path: &str, content: &[u8]) {
        let full = self.root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, content).unwrap();
    }

    fn commit(&self, msg: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", msg]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn run(&self, dir: &Path, args: &[&str]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        cmd.args(args).current_dir(dir);
        isolate(&mut cmd, &self.home);
        cmd.output().unwrap()
    }

    fn complexity(&self, rev: &str) -> Output {
        self.run(&self.root, &["complexity", rev])
    }

    fn loose_object(&self, oid: &str) -> PathBuf {
        self.root
            .join(".git/objects")
            .join(&oid[..2])
            .join(&oid[2..])
    }
}

/// Знімає захист запису з loose-об'єкта Git, щоб його можна було змінити чи вилучити.
#[cfg(unix)]
fn make_writable(path: &Path) {
    set_mode(path, 0o644);
}

#[cfg(not(unix))]
fn make_writable(path: &Path) {
    let mut perm = fs::metadata(path).unwrap().permissions();
    // На Windows атрибут readonly єдиний засіб захисту запису; Unix-семантики світового запису тут немає.
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    fs::set_permissions(path, perm).unwrap();
}

fn json_of(out: &Output) -> serde_json::Value {
    assert!(out.stdout.ends_with(b"\n"));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn pairs(v: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
    v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["path"].as_str().unwrap().to_string(),
                f["cyclomatic"].clone(),
            )
        })
        .collect()
}

const IF_ELSE: &str = "export function f(x: number) { if (x) { return 1; } else { return 2; } }\n";

#[test]
fn corpus_pair_matches_expected_scores_through_cli() {
    let repo = Repo::new("corpus");
    let tsv = fs::read_to_string(format!("{FIXTURES}/expected.tsv")).unwrap();
    let mut rows = tsv.lines();
    assert_eq!(rows.next(), Some("path\tpair\tcyclomatic"));
    let mut expected = Vec::new();
    for row in rows {
        let f: Vec<&str> = row.split('\t').collect();
        repo.write(f[0], &fs::read(format!("{FIXTURES}/{}", f[0])).unwrap());
        expected.push((
            f[0].to_string(),
            serde_json::json!(f[2].parse::<u64>().unwrap()),
        ));
    }
    assert_eq!(expected.len(), 2);
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    let sha = repo.commit("corpus");
    let first = repo.complexity(&sha);
    let second = repo.complexity(&sha);
    for out in [&first, &second] {
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stderr.is_empty());
    }
    assert_eq!(first.stdout, second.stdout);
    let v = json_of(&first);
    assert_eq!(pairs(&v), expected);
    assert_eq!(v["total"], 3);
    assert_eq!(v["complete"], true);
    assert_eq!(v["sha"], sha.as_str());
}

#[test]
fn old_commit_inventory_ignores_later_and_local_changes() {
    let repo = Repo::new("inventory");
    repo.write("a.ts", IF_ELSE.as_bytes());
    repo.write("dir/a.ts", IF_ELSE.as_bytes());
    repo.write("src/deep/x.test.ts", b"function t() { return 1; }\n");
    repo.write("types.d.ts", b"export declare function g(): void;\n");
    repo.write("run.ts", b"function r() { return 1; }\n");
    repo.write("x.tsx", IF_ELSE.as_bytes());
    for skipped in ["U.TS", "x.py", "x.go", "X.TSX"] {
        repo.write(skipped, IF_ELSE.as_bytes());
    }
    // `add -A` стоїть першим: він вилучив би з індексу записи без файла в робочій теці.
    repo.git(&["add", "-A"]);
    let target = repo.home.join("link-target");
    fs::write(&target, b"a.ts").unwrap();
    let link_blob = repo.git(&["hash-object", "-w", target.to_str().unwrap()]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{link_blob},link.ts"),
    ]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,sub.ts",
    ]);
    repo.git(&["update-index", "--chmod=+x", "run.ts"]);
    repo.git(&["commit", "-q", "-m", "one"]);
    let old = repo.git(&["rev-parse", "HEAD"]);
    let modes = repo.git(&["ls-tree", &old, "a.ts", "run.ts", "link.ts", "sub.ts"]);
    let modes: Vec<&str> = modes
        .lines()
        .map(|l| l.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(modes, ["100644", "120000", "100755", "160000"]);
    let old_stdout = repo.complexity(&old).stdout;

    repo.write("a.ts", b"const changed = 1;\n");
    repo.write("later.ts", b"function l() {}\n");
    repo.commit("two");
    repo.write("a.ts", b"function staged() { return 1; }\n");
    repo.git(&["add", "a.ts"]);
    repo.write("a.ts", b"function worktree() { if (a) {} if (b) {} }\n");
    repo.write("untracked.ts", b"function u() {}\n");

    let expected = vec![
        ("a.ts", 2),
        ("dir/a.ts", 2),
        ("run.ts", 1),
        ("src/deep/x.test.ts", 1),
        ("types.d.ts", 0),
        ("x.tsx", 2),
    ];
    let expected: Vec<(String, serde_json::Value)> = expected
        .into_iter()
        .map(|(p, n)| (p.to_string(), serde_json::json!(n)))
        .collect();
    for rev in [old.as_str(), &old[..10], "main~1"] {
        let out = repo.run(&repo.root.join("src/deep"), &["complexity", rev]);
        assert_eq!(out.status.code(), Some(0), "{rev}");
        assert!(out.stderr.is_empty());
        let v = json_of(&out);
        assert_eq!(v["sha"], old.as_str());
        assert_eq!(pairs(&v), expected, "{rev}");
        assert_eq!(v["total"], 8);
        assert_eq!(out.stdout, old_stdout);
    }

    // Локальний звіт читає диск: змінений і невідстежуваний файли видно, індекс не впливає.
    let local = repo.run(&repo.root, &["complexity", "--path", "."]);
    assert_eq!(local.status.code(), Some(0));
    assert!(local.stderr.is_empty());
    let v = json_of(&local);
    assert!(v.as_object().unwrap().contains_key("sha"));
    assert!(v["sha"].is_null());
    assert_eq!(v["scope"]["input"], "directory");
    let expected: Vec<(String, serde_json::Value)> = [
        ("a.ts", 3),
        ("dir/a.ts", 2),
        ("later.ts", 1),
        ("run.ts", 1),
        ("src/deep/x.test.ts", 1),
        ("types.d.ts", 0),
        ("untracked.ts", 1),
        ("x.tsx", 2),
    ]
    .into_iter()
    .map(|(p, n)| (p.to_string(), serde_json::json!(n)))
    .collect();
    assert_eq!(pairs(&v), expected);
    assert_eq!(v["total"], 11);
    assert_eq!(repo.complexity(&old).stdout, old_stdout);
}

#[test]
fn git_tree_non_utf8_name_is_reported_as_path_bytes_without_checkout() {
    let repo = Repo::new("tree-bytes");
    let blob = repo.git_stdin(&["hash-object", "-w", "--stdin"], b"function f() {}\n");
    // Ім'я йде в індекс байтами, без файла в робочій теці й без перекодування.
    let mut info = format!("100644 {blob}\t").into_bytes();
    info.extend_from_slice(b"d\xffir/\xff.ts\n");
    repo.git_stdin(&["update-index", "--add", "--index-info"], &info);
    repo.git(&["commit", "-q", "-m", "bytes"]);
    let out = repo.complexity("HEAD");
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["files"].as_array().unwrap().len(), 1);
    assert!(v["files"][0]["path"].is_null());
    assert_eq!(
        v["files"][0]["pathBytes"],
        "64ff6972 2fff2e7473".replace(' ', "")
    );
}

#[test]
fn single_operand_with_leading_dash_is_a_revision() {
    let repo = Repo::new("dash");
    repo.write("a.ts", b"function a() {}\n");
    let sha = repo.commit("one");
    repo.git(&["branch", "-q", "--", "dash-branch"]);
    repo.git(&["update-ref", "refs/heads/-d", &sha]);
    for op in ["-d", "--path"] {
        let out = repo.complexity(op);
        // `-d` розв'язується як гілка, `--path` — ні, але це помилка Git, а не аргументів.
        if op == "-d" {
            assert_eq!(out.status.code(), Some(0), "{op}");
            assert_eq!(json_of(&out)["sha"], sha.as_str());
        } else {
            assert_eq!(out.status.code(), Some(2));
            assert!(
                !String::from_utf8(out.stderr)
                    .unwrap()
                    .contains("osavul --help")
            );
        }
    }
    // Іменем файла операнд не стає локальним входом.
    repo.write("HEAD", b"function h() {}\n");
    let out = repo.complexity("HEAD");
    assert_eq!(json_of(&out)["sha"], sha.as_str());
}

// Виявляє втрату успішних файлів поруч зі збійними, код виходу не 1 або різні байти двох запусків.
#[test]
fn per_file_failures_keep_other_files_and_are_reproducible() {
    let repo = Repo::new("failures");
    repo.write("a_zero.ts", b"export const z = 1;\n");
    repo.write("b_syntax.ts", b"function (\n");
    repo.write("c_utf8.ts", &[0xff, 0xfe, b'x']);
    repo.write("d_ok.ts", b"function f() { return 1; }\n");
    let sha = repo.commit("mixed");
    let first = repo.complexity(&sha);
    let second = repo.complexity(&sha);
    for out in [&first, &second] {
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stderr.is_empty());
    }
    assert_eq!(first.stdout, second.stdout);
    let v = json_of(&first);
    assert_eq!(v["complete"], false);
    assert!(v["total"].is_null());
    let files = v["files"].as_array().unwrap();
    assert_eq!(files[0]["cyclomatic"], 0);
    assert!(files[0].get("error").is_none());
    assert!(files[1]["cyclomatic"].is_null());
    assert_eq!(files[1]["error"], "syntax-error");
    assert!(files[2]["cyclomatic"].is_null());
    assert_ne!(files[2]["error"], files[1]["error"]);
    assert_eq!(files[3]["cyclomatic"], 1);
}

#[test]
fn unreadable_blob_keeps_path_and_later_objects_are_still_scored() {
    let repo = Repo::new("blob");
    repo.write("a.ts", b"function a() { return 1; }\n");
    repo.write("b.ts", b"function b() { return 2; }\n");
    repo.write("c.ts", b"function c() { if (1) { return 3; } }\n");
    let sha = repo.commit("three");
    let oid = repo.git(&["rev-parse", "HEAD:b.ts"]);
    let obj = repo.loose_object(&oid);
    make_writable(&obj);
    fs::write(&obj, b"not a zlib stream").unwrap();

    let first = repo.complexity(&sha);
    let second = repo.complexity(&sha);
    for out in [&first, &second] {
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stderr.is_empty());
    }
    assert_eq!(first.stdout, second.stdout);
    let v = json_of(&first);
    assert_eq!(v["complete"], false);
    assert!(v["total"].is_null());
    let files = v["files"].as_array().unwrap();
    assert_eq!(files[0]["cyclomatic"], 1);
    assert_eq!(files[1]["path"], "b.ts");
    assert!(files[1]["cyclomatic"].is_null());
    assert_eq!(files[1]["error"], "read-error");
    assert_eq!(files[2]["cyclomatic"], 2);
}

#[test]
fn unreadable_tree_is_fatal() {
    let repo = Repo::new("tree");
    repo.write("a.ts", b"function a() {}\n");
    let sha = repo.commit("one");
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    let obj = repo.loose_object(&tree);
    make_writable(&obj);
    fs::remove_file(&obj).unwrap();
    let out = repo.complexity(&sha);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
}

#[test]
fn unknown_revision_outside_repository_and_missing_git_are_fatal() {
    let repo = Repo::new("fatal");
    repo.write("a.ts", b"function a() {}\n");
    repo.commit("one");
    let unknown = repo.complexity("no-such-rev");
    repo.write("b.ts", b"function b() {}\n");
    let second = repo.commit("first release");
    repo.git(&["tag", "release", "HEAD~1"]);
    repo.git(&["branch", "release", "HEAD"]);
    let ambiguous = repo.complexity("release");
    // Вираз пошуку за повідомленням Git розв'язує однозначно.
    let by_message = repo.complexity(":/first release");
    assert_eq!(by_message.status.code(), Some(0));
    assert_eq!(json_of(&by_message)["sha"], second.as_str());
    assert_eq!(
        json_of(&repo.complexity("refs/heads/release"))["sha"],
        second.as_str()
    );
    assert_eq!(
        json_of(&repo.complexity("refs/tags/release"))["sha"],
        repo.git(&["rev-parse", "HEAD~1"]).as_str()
    );
    let outside = {
        let dir = outside_dir(&repo.home, &repo.home, "outside");
        let mut cmd = outside_command(env!("CARGO_BIN_EXE_osavul"), &dir, &repo.home);
        cmd.args(["complexity", "HEAD"]);
        cmd.output().unwrap()
    };
    let no_git = {
        let empty = repo.home.join("empty-path");
        fs::create_dir_all(&empty).unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        cmd.args(["complexity", "HEAD"])
            .current_dir(&repo.root)
            .env("PATH", &empty);
        cmd.output().unwrap()
    };
    for out in [&unknown, &ambiguous, &outside, &no_git] {
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }
}

/// URL локального транспорту: лише `file://` змушує Git справді фільтрувати об'єкти.
fn file_url(path: &Path) -> String {
    let p = path.display().to_string();
    // Роздільник замінюємо лише на Windows: у POSIX `\` є частиною імені.
    #[cfg(windows)]
    let p = p.replace('\\', "/");
    if p.starts_with('/') {
        format!("file://{p}")
    } else {
        format!("file:///{p}")
    }
}

#[test]
fn partial_clone_does_not_fetch_missing_blobs() {
    let source = Repo::new("partial-src");
    source.write("a.ts", b"function a() {}\n");
    source.commit("one");
    source.git(&["config", "uploadpack.allowFilter", "true"]);
    let clone = source.home.join("clone");
    let mut cmd = Command::new("git");
    cmd.args(["clone", "-q", "--filter=blob:none", "--no-checkout"])
        .arg(file_url(&source.root))
        .arg(&clone);
    isolate(&mut cmd, &source.home);
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = source.run(&clone, &["complexity", "HEAD"]);
    assert_eq!(out.status.code(), Some(1));
    let v = json_of(&out);
    assert_eq!(v["files"][0]["error"], "read-error");
    assert!(v["total"].is_null());
    let mut cmd = Command::new("git");
    cmd.args(["rev-list", "--objects", "--missing=print", "HEAD"])
        .current_dir(&clone);
    isolate(&mut cmd, &source.home);
    cmd.env("GIT_NO_LAZY_FETCH", "1");
    let listing = String::from_utf8(cmd.output().unwrap().stdout).unwrap();
    assert!(
        listing.lines().any(|l| l.starts_with('?')),
        "blob must stay missing: {listing}"
    );
}

// Виявляє ігнорування помилки запису чи скидання звіту в `emit`: код має бути 2 з діагностикою.
#[test]
fn stdout_write_failure_is_fatal() {
    let repo = Repo::new("full");
    repo.write("a.ts", b"function a() {}\n");
    repo.commit("one");
    let run = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        cmd.args(["complexity", "HEAD"]).current_dir(&repo.root);
        isolate(&mut cmd, &repo.home);
        cmd
    };
    // Контроль: справний вхід дає непорожній звіт, тож відмова нижче стосується лише запису.
    let ok = run().output().unwrap();
    assert_eq!(ok.status.code(), Some(0));
    assert!(!ok.stdout.is_empty());

    // Читальний кінець закрито до старту процесу: запис у stdout завершується помилкою.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut cmd = run();
    cmd.stdout(writer);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let reason = stderr
        .trim_end()
        .strip_prefix("osavul: не вдалося записати звіт: ")
        .unwrap_or_else(|| panic!("неочікувана діагностика: {stderr}"));
    assert!(!reason.is_empty(), "порожня причина: {stderr}");
}

fn local_dir(name: &str) -> PathBuf {
    // Від root дочірній процес з UID 65534 має пройти шлях до теки, а приватний
    // каталог checkout (0700) цього не дозволяє, тож фікстури лежать у /tmp.
    #[cfg(unix)]
    let root = is_root();
    #[cfg(not(unix))]
    let root = false;
    let base = if root {
        PathBuf::from("/tmp").join(format!("osavul-local-{}", std::process::id()))
    } else {
        PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
    };
    fs::create_dir_all(&base).unwrap();
    #[cfg(unix)]
    if root {
        set_mode(&base, 0o755);
    }
    let dir = base.join(format!("loc-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    #[cfg(unix)]
    set_mode(&dir, 0o755);
    dir
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Забороняє читання файла, доки живе значення: на POSIX — правами 000, на Windows — утримуваним
/// дескриптором без спільного доступу. Права відновлюються й у разі паніки тесту.
struct ReadDenied {
    #[cfg(unix)]
    path: PathBuf,
    #[cfg(windows)]
    _handle: fs::File,
}

impl ReadDenied {
    #[cfg(unix)]
    fn new(path: &Path) -> Self {
        set_mode(path, 0o000);
        ReadDenied {
            path: path.to_path_buf(),
        }
    }

    #[cfg(windows)]
    fn new(path: &Path) -> Self {
        use std::os::windows::fs::OpenOptionsExt;
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .unwrap();
        ReadDenied { _handle: handle }
    }
}

#[cfg(unix)]
impl Drop for ReadDenied {
    fn drop(&mut self) {
        set_mode(&self.path, 0o644);
    }
}

/// Запуск без Git у PATH; `restricted` — непривілейований користувач, якщо тест іде від root
/// (інакше root обходить заборону читання). Копія бінарника унікальна для фікстури, бо спільна
/// копія під час паралельних запусків дає `ExecutableFileBusy`.
fn local_run(dir: &Path, args: &[&str], restricted: bool) -> Output {
    let empty = dir.parent().unwrap().join("empty-path");
    fs::create_dir_all(&empty).unwrap();
    let original = PathBuf::from(env!("CARGO_BIN_EXE_osavul"));
    #[cfg(unix)]
    let drop_root = restricted && is_root();
    #[cfg(not(unix))]
    let _ = restricted;
    #[cfg(unix)]
    let bin = if drop_root {
        // Бінарник теж може лежати під приватним каталогом: копіюємо в доступне місце.
        let copy = dir.parent().unwrap().join(format!(
            "osavul-bin-{}",
            dir.file_name().unwrap().to_string_lossy()
        ));
        if !copy.exists() {
            fs::copy(&original, &copy).unwrap();
            set_mode(&copy, 0o755);
        }
        set_mode(&empty, 0o755);
        copy
    } else {
        original
    };
    #[cfg(not(unix))]
    let bin = original;
    // Паралельний fork іншого тесту може на мить утримати відкритим дескриптор запису копії.
    for attempt in 0.. {
        let mut cmd = Command::new(&bin);
        cmd.args(args).current_dir(dir).env("PATH", &empty);
        #[cfg(unix)]
        if drop_root {
            std::os::unix::process::CommandExt::uid(&mut cmd, 65534);
            std::os::unix::process::CommandExt::gid(&mut cmd, 65534);
        }
        match cmd.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 50 => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            r => return r.expect("не вдалося запустити osavul"),
        }
    }
    unreachable!()
}

#[cfg(unix)]
fn is_root() -> bool {
    let out = Command::new("id").arg("-u").output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim() == "0"
}

fn copy_corpus(dir: &Path) {
    for f in ["straight.ts", "branch.ts"] {
        fs::copy(format!("{FIXTURES}/{f}"), dir.join(f)).unwrap();
    }
}

#[test]
fn local_corpus_works_outside_git_for_files_and_directory() {
    let root = local_dir("corpus");
    let dir = outside_dir(&root, &root, "work");
    copy_corpus(&dir);
    let empty = root.join("empty-path");
    fs::create_dir_all(&empty).unwrap();
    for (arg, input, expected) in [
        ("straight.ts", "file", vec![("straight.ts", 1)]),
        ("branch.ts", "file", vec![("branch.ts", 2)]),
        (".", "directory", vec![("branch.ts", 2), ("straight.ts", 1)]),
    ] {
        let run = || {
            let mut cmd = outside_command(env!("CARGO_BIN_EXE_osavul"), &dir, &root);
            cmd.args(["complexity", "--path", arg]).env("PATH", &empty);
            cmd.output().unwrap()
        };
        let first = run();
        let second = run();
        assert_eq!(first.status.code(), Some(0), "{arg}");
        assert!(first.stderr.is_empty());
        assert_eq!(first.stdout, second.stdout);
        let v = json_of(&first);
        assert!(v.as_object().unwrap().contains_key("sha"));
        assert!(v["sha"].is_null());
        assert_eq!(v["scope"]["input"], input);
        assert_eq!(v["complete"], true);
        let expected: Vec<(String, serde_json::Value)> = expected
            .into_iter()
            .map(|(p, n)| (p.to_string(), serde_json::json!(n)))
            .collect();
        assert_eq!(pairs(&v), expected);
        assert_eq!(
            v["total"],
            expected.iter().map(|e| e.1.as_u64().unwrap()).sum::<u64>()
        );
    }
}

#[test]
fn local_empty_selection_is_complete_zero() {
    let dir = local_dir("empty");
    fs::write(dir.join("a.py"), b"x").unwrap();
    let out = local_run(&dir, &["complexity", "--path", "."], false);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(
        (
            v["files"].as_array().unwrap().len(),
            v["complete"].clone(),
            v["total"].clone()
        ),
        (0, true.into(), 0.into())
    );
    assert_eq!(
        v["scope"]["skipped"],
        serde_json::json!({"unsupported": {".py": 1}, "generated": {}})
    );
    assert!(
        out.stdout
            .windows(b"\"skipped\":{\"unsupported\":{\".py\":1},\"generated\":{}}}".len())
            .any(|w| w == b"\"skipped\":{\"unsupported\":{\".py\":1},\"generated\":{}}}")
    );
}

#[test]
fn local_nested_unicode_name_is_reported_exactly() {
    let dir = local_dir("unicode");
    fs::create_dir_all(dir.join("дані")).unwrap();
    fs::write(dir.join("дані").join("🌿.ts"), b"function f() {}\n").unwrap();
    let out = local_run(&dir, &["complexity", "--path", "."], false);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(v["files"][0]["path"], "дані/🌿.ts");
    assert!(v["files"][0].get("pathBytes").is_none_or(|b| b.is_null()));
}

// Фізичне ім'я з невалідним UTF-8 можна створити на Linux; APFS таких імен не допускає, а Windows
// подає імена інакше. Байти шляху з дерева Git перевіряє окремий тест без checkout.
#[cfg(target_os = "linux")]
#[test]
fn local_non_utf8_name_is_reported_as_path_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let dir = local_dir("bytes");
    fs::write(
        dir.join(std::ffi::OsStr::from_bytes(b"\xff.ts")),
        b"function f() {}\n",
    )
    .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["complexity", "--path"]).arg(&dir);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert!(v["files"][0]["path"].is_null());
    assert_eq!(v["files"][0]["pathBytes"], "ff2e7473");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["complexity", "--path"])
        .arg(dir.join(std::ffi::OsStr::from_bytes(b"\xff.ts")));
    let single = cmd.output().unwrap();
    assert_eq!(single.status.code(), Some(0));
    assert_eq!(json_of(&single)["files"][0]["pathBytes"], "ff2e7473");
}

#[test]
fn local_mixed_failures_report_each_reason_and_keep_later_files() {
    let dir = local_dir("mixed");
    fs::write(dir.join("a_zero.ts"), b"export const z = 1;\n").unwrap();
    fs::write(dir.join("b_syntax.ts"), b"function (\n").unwrap();
    fs::write(dir.join("c_utf8.ts"), [0xff, 0xfe, b'x']).unwrap();
    fs::write(dir.join("d_ok.ts"), b"function f() { return 1; }\n").unwrap();
    let first = local_run(&dir, &["complexity", "--path", "."], false);
    let second = local_run(&dir, &["complexity", "--path", "."], false);
    assert_eq!(first.status.code(), Some(1));
    assert!(first.stderr.is_empty());
    assert_eq!(first.stdout, second.stdout);
    let v = json_of(&first);
    assert_eq!(v["complete"], false);
    assert!(v["total"].is_null());
    let got: Vec<_> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["path"].as_str().unwrap().to_string(),
                f["cyclomatic"].clone(),
                f.get("error").cloned(),
            )
        })
        .collect();
    let null = serde_json::Value::Null;
    assert_eq!(
        got,
        vec![
            ("a_zero.ts".to_string(), 0.into(), None),
            (
                "b_syntax.ts".to_string(),
                null.clone(),
                Some("syntax-error".into())
            ),
            ("c_utf8.ts".to_string(), null, Some("invalid-utf8".into())),
            ("d_ok.ts".to_string(), 1.into(), None),
        ]
    );
}

fn assert_fatal(out: &Output) {
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
}

#[test]
fn local_fatal_inputs_have_empty_stdout() {
    let dir = local_dir("fatal");
    fs::write(dir.join("a.txt"), b"x").unwrap();
    assert_fatal(&local_run(
        &dir,
        &["complexity", "--path", "missing.ts"],
        false,
    ));
    assert_fatal(&local_run(&dir, &["complexity", "--path", "a.txt"], false));
}

#[test]
fn local_unreadable_file_keeps_record_and_scores_the_next_file() {
    let dir = local_dir("unreadable");
    fs::write(dir.join("a.ts"), b"function a() {}\n").unwrap();
    fs::write(dir.join("b.ts"), b"function b() {}\n").unwrap();
    fs::write(dir.join("c.ts"), b"function c() { if (1) {} }\n").unwrap();
    #[cfg(unix)]
    for f in ["a.ts", "b.ts", "c.ts"] {
        set_mode(&dir.join(f), 0o644);
    }
    let control = local_run(&dir, &["complexity", "--path", "."], true);
    assert_eq!(
        control.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&control.stderr)
    );
    let _denied = ReadDenied::new(&dir.join("b.ts"));
    let out = local_run(&dir, &["complexity", "--path", "."], true);
    assert_eq!(out.status.code(), Some(1));
    let v = json_of(&out);
    assert_eq!(v["files"][0]["cyclomatic"], 1);
    assert_eq!(v["files"][1]["path"], "b.ts");
    assert!(v["files"][1]["cyclomatic"].is_null());
    assert_eq!(v["files"][1]["error"], "read-error");
    assert_eq!(v["files"][2]["cyclomatic"], 2);
    assert!(v["total"].is_null());
    assert_eq!(v["complete"], false);
}

#[cfg(unix)]
#[test]
fn local_unlistable_nested_directory_is_fatal_even_after_good_files() {
    let dir = local_dir("unlistable");
    fs::write(dir.join("a.ts"), b"function a() {}\n").unwrap();
    set_mode(&dir.join("a.ts"), 0o644);
    let sub = dir.join("sub");
    fs::create_dir(&sub).unwrap();
    set_mode(&sub, 0o755);
    fs::write(sub.join("b.ts"), b"function b() {}\n").unwrap();
    set_mode(&sub.join("b.ts"), 0o644);
    let control = local_run(&dir, &["complexity", "--path", "."], true);
    assert_eq!(
        control.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&control.stderr)
    );
    set_mode(&sub, 0o000);
    let out = local_run(&dir, &["complexity", "--path", "."], true);
    set_mode(&sub, 0o755);
    assert_fatal(&out);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("sub"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const ONE_IF: &str = "export function f(x: number) { if (x) { return 1; } }\n";

#[test]
fn metric_option_errors_are_usage_errors_before_source_access() {
    for args in [
        &["complexity", "HEAD", "--metric"][..],
        &["complexity", "HEAD", "--metric", "other"],
        &["complexity", "HEAD", "--metric", "Cognitive"],
        &["complexity", "HEAD", "--metric", "Loc"],
        &["complexity", "--path", "a.ts", "--metric", "Loc"],
        &[
            "complexity",
            "HEAD",
            "--metric",
            "cognitive",
            "--metric",
            "cognitive",
        ],
        &["complexity", "HEAD", "--metric", "cognitive", "extra"],
        &["complexity", "HEAD", "--metrics", "cognitive"],
        &["complexity", "--path", "a.ts", "--metric"],
        &["complexity", "--path", "a.ts", "--metric", "other"],
        &[
            "complexity",
            "--path",
            "a.ts",
            "--metric",
            "cognitive",
            "extra",
        ],
    ] {
        assert_usage_error(args);
    }
}

#[test]
fn metric_value_outside_utf8_is_usage_error() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["complexity", "HEAD", "--metric"])
        .arg(invalid_text_arg("cog", "nitive"));
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("osavul --help")
    );
}

#[test]
fn bare_metric_operand_is_a_revision() {
    let repo = Repo::new("metric-operand");
    repo.write("a.ts", ONE_IF.as_bytes());
    let sha = repo.commit("one");
    repo.git(&["update-ref", "refs/heads/--metric", &sha]);
    let out = repo.complexity("--metric");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(json_of(&out)["sha"], sha.as_str());
}

#[test]
fn commit_metric_selects_methodology_and_score_key() {
    let repo = Repo::new("metric-commit");
    repo.write("a.ts", ONE_IF.as_bytes());
    repo.commit("one");
    let out = repo.run(&repo.root, &["complexity", "HEAD", "--metric", "cognitive"]);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(
        v["methodologies"],
        serde_json::json!([{"id": "ts-cognitive", "version": 2}, {"id": "js-cognitive", "version": 1}, {"id": "rust-cognitive", "version": 1}])
    );
    assert_eq!(v["files"][0]["cognitive"], 1);
    assert!(v["files"][0].get("cyclomatic").is_none());
    assert_eq!(v["total"], 1);

    let out = repo.run(&repo.root, &["complexity", "HEAD", "--metric", "loc"]);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(
        v["methodologies"],
        serde_json::json!([{"id": "ts-loc", "version": 2}, {"id": "js-loc", "version": 1}, {"id": "rust-loc", "version": 1}])
    );
    assert_eq!(v["files"][0]["loc"], 1);
    assert_eq!(v["total"], 1);

    let implicit = repo.complexity("HEAD");
    let explicit = repo.run(
        &repo.root,
        &["complexity", "HEAD", "--metric", "cyclomatic"],
    );
    assert_eq!(implicit.status.code(), Some(0));
    assert_eq!(implicit.status.code(), explicit.status.code());
    assert_eq!(implicit.stdout, explicit.stdout);
    let v = json_of(&implicit);
    assert_eq!(v["methodologies"][0]["id"], "ts-cyclomatic");
    assert_eq!(v["files"][0]["cyclomatic"], 2);
}

#[test]
fn local_metric_selects_methodology_and_score_key() {
    let dir = local_dir("metric");
    fs::write(dir.join("a.ts"), ONE_IF).unwrap();
    let out = local_run(
        &dir,
        &["complexity", "--path", "a.ts", "--metric", "cognitive"],
        false,
    );
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(
        v["methodologies"],
        serde_json::json!([{"id": "ts-cognitive", "version": 2}, {"id": "js-cognitive", "version": 1}, {"id": "rust-cognitive", "version": 1}])
    );
    assert_eq!(v["files"][0]["cognitive"], 1);
    assert!(v["files"][0].get("cyclomatic").is_none());
    assert_eq!(v["total"], 1);

    let out = local_run(
        &dir,
        &["complexity", "--path", "a.ts", "--metric", "loc"],
        false,
    );
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(
        v["methodologies"],
        serde_json::json!([{"id": "ts-loc", "version": 2}, {"id": "js-loc", "version": 1}, {"id": "rust-loc", "version": 1}])
    );
    assert_eq!(v["files"][0]["loc"], 1);
    assert_eq!(v["total"], 1);

    let implicit = local_run(&dir, &["complexity", "--path", "a.ts"], false);
    let explicit = local_run(
        &dir,
        &["complexity", "--path", "a.ts", "--metric", "cyclomatic"],
        false,
    );
    assert_eq!(implicit.status.code(), Some(0));
    assert_eq!(implicit.status.code(), explicit.status.code());
    assert_eq!(implicit.stdout, explicit.stdout);
    assert_eq!(json_of(&implicit)["files"][0]["cyclomatic"], 2);
}

// Виявляє код виходу не 1 або втрату JSON, коли збій одного файла робить звіт неповним.
#[test]
fn cognitive_file_failure_gives_incomplete_report_with_exit_one() {
    let dir = local_dir("metric-fail");
    fs::write(dir.join("a.ts"), b"function (").unwrap();
    fs::write(dir.join("b.ts"), ONE_IF).unwrap();
    let out = local_run(
        &dir,
        &["complexity", "--path", ".", "--metric", "cognitive"],
        false,
    );
    assert_eq!(out.status.code(), Some(1));
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    assert!(v["total"].is_null());
    assert!(v["files"][0]["cognitive"].is_null());
    assert_eq!(v["files"][0]["error"], "syntax-error");
    assert_eq!(v["files"][1]["cognitive"], 1);
}

const DUP_BLOCK: &str = "function f(a: number, b: number) {\n  const x = a + b;\n  const y = a - b;\n  const z = a * b;\n  const w = a / b;\n  const v = a % b;\n  const u = x + y + z;\n  const t = w + v + u;\n  const s = t + x + y;\n  const r = s + z + w;\n  const q = r * s * t + u * v * w + x * y * z;\n  const p = q - r - s - t - u - v - w - x - y - z;\n  const o = p + q + r + s + t + u + v + w + x + y + z;\n  return r + v + u + t + o + p + q;\n}\n";

#[test]
fn duplication_reports_cross_file_group_from_commit() {
    let repo = Repo::new("dup-commit");
    repo.write("a.ts", DUP_BLOCK.as_bytes());
    repo.write("b.ts", DUP_BLOCK.as_bytes());
    let sha = repo.commit("dup");
    let out = repo.run(&repo.root, &["duplication", &sha]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["sha"], sha.as_str());
    assert_eq!(
        v["methodologies"],
        serde_json::json!([
            {"id": "ts-duplication", "version": 3},
            {"id": "rust-duplication", "version": 1}
        ])
    );
    assert_eq!(
        v["scope"]["suffixes"],
        serde_json::json!([
            ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".rs"
        ])
    );
    assert_eq!(v["scope"]["input"], "git-tree");
    let groups = v["duplications"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    let blocks = groups[0]["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0]["path"], "a.ts");
    assert_eq!(blocks[1]["path"], "b.ts");
    assert_eq!(v["total"]["duplicatedFiles"], 2);
}

#[test]
fn duplication_commit_groups_ts_with_js_partner() {
    let repo = Repo::new("dup-commit-js");
    // Анотації типів у `.js` відхиляються, тож спільний блок — валідний і для JS, і для TS.
    let shared = DUP_BLOCK.replace(": number", "");
    repo.write("a.ts", shared.as_bytes());
    repo.write("b.js", shared.as_bytes());
    repo.write("c.min.js", shared.as_bytes());
    let sha = repo.commit("dup");
    let out = repo.run(&repo.root, &["duplication", &sha]);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    let blocks = v["duplications"][0]["blocks"].as_array().unwrap();
    let paths: Vec<_> = blocks.iter().map(|b| b["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["a.ts", "b.js"]);
    assert_eq!(v["total"]["duplicatedFiles"], 2);
    assert_eq!(
        v["scope"]["skipped"]["generated"],
        serde_json::json!({".js": 1})
    );
}

#[test]
fn duplication_local_file_and_directory_without_git() {
    let dir = local_dir("dup-local");
    fs::write(dir.join("a.ts"), DUP_BLOCK).unwrap();
    fs::write(dir.join("b.ts"), DUP_BLOCK).unwrap();
    let out = local_run(&dir, &["duplication", "--path", "."], false);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert!(v["sha"].is_null());
    assert_eq!(v["scope"]["input"], "directory");
    assert_eq!(v["duplications"].as_array().unwrap().len(), 1);
    let out = local_run(&dir, &["duplication", "--path", "a.ts"], false);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(v["scope"]["input"], "file");
    assert!(v["duplications"].as_array().unwrap().is_empty());
}

// Виявляє змішування кодів 1 (неповний звіт із JSON) і 2 (фатальна помилка без `stdout`).
#[test]
fn duplication_selects_rust_by_exact_suffix_and_nested_target() {
    let dir = local_dir("dup-rs-select");
    let w = |p: &str, c: &str| {
        let full = dir.join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    };
    for p in [
        "a.rs",
        "sub/target/n.rs",
        "sub/target/n.ts",
        "target/t.rs",
        "U.RS",
        "u.Rs",
    ] {
        w(
            p,
            if p.ends_with(".ts") {
                "const a = 1;\n"
            } else {
                "fn a() {}\n"
            },
        );
    }
    let paths = |out: &Output| -> Vec<String> {
        json_of(out)["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["path"].as_str().unwrap().to_string())
            .collect()
    };
    let out = local_run(&dir, &["duplication", "--path", "."], false);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(paths(&out), ["a.rs", "sub/target/n.ts"]);
    let out = local_run(&dir, &["duplication", "--path", "target"], false);
    assert_eq!(paths(&out), ["t.rs"]);
    let out = local_run(&dir, &["duplication", "--path", "sub/target/n.rs"], false);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(paths(&out).len(), 1);
}

#[test]
fn duplication_commit_includes_tracked_rust_under_target_without_rustc() {
    let repo = Repo::new("dup-commit-rs");
    repo.write("a.rs", b"fn a() {}\n");
    repo.write("target/b.rs", b"fn b() {}\n");
    repo.write("c.RS", b"fn c() {}\n");
    let sha = repo.commit("rs");
    let out = repo.run(&repo.root, &["duplication", &sha]);
    assert_eq!(out.status.code(), Some(0));
    let names: Vec<_> = json_of(&out)["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["a.rs", "target/b.rs"]);
}

#[test]
fn duplication_incomplete_report_exits_one_and_fatal_exits_two() {
    let dir = local_dir("dup-incomplete");
    fs::write(dir.join("a.ts"), DUP_BLOCK).unwrap();
    fs::write(dir.join("bad.ts"), "let = = ;\n").unwrap();
    let out = local_run(&dir, &["duplication", "--path", "."], false);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    assert!(v["total"].is_null());
    let out = local_run(&dir, &["duplication", "--path", "missing"], false);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
}

#[test]
fn duplication_single_operand_with_leading_dash_is_a_revision() {
    let repo = Repo::new("dup-dash");
    repo.write("a.ts", b"function a() {}\n");
    let sha = repo.commit("one");
    repo.git(&["update-ref", "refs/heads/-d", &sha]);
    let out = repo.run(&repo.root, &["duplication", "-d"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(json_of(&out)["sha"], sha.as_str());
    let out = repo.run(&repo.root, &["duplication", "--path"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(
        !String::from_utf8(out.stderr)
            .unwrap()
            .contains("osavul --help")
    );
}

const COV_SRC: &[u8] = b"function f(a: number) {\n  if (a) {\n    return 1;\n  }\n  return 2;\n}\n";

fn cov_lcov(path: &str) -> String {
    format!(
        "SF:{path}\nDA:1,1\nDA:2,1\nDA:3,0\nDA:5,1\nBRDA:2,0,0,1\nBRDA:2,0,1,-\nend_of_record\n"
    )
}

// Виявляє прийняття неповних чи неприпустимих аргументів `coverage` замість коду 2.
#[test]
fn coverage_argument_errors_are_usage_errors() {
    assert_usage_error(&["coverage"]);
    assert_usage_error(&["coverage", "HEAD"]);
    assert_usage_error(&["coverage", "--path", "."]);
    assert_usage_error(&["coverage", "--path", ".", "--lcov"]);
    assert_usage_error(&["coverage", "HEAD", "--lcov", "a", "--tests"]);
    assert_usage_error(&["coverage", "HEAD", "--lcov", "a", "--tests", "--lcov", "b"]);
    assert_usage_error(&["coverage", "HEAD", "--lcov", "a", "--bogus"]);
    assert_usage_error(&["coverage", "HEAD", "--lcov", "a", "extra"]);
    assert_usage_error(&["coverage", "--path", ".", "--lcov", "a", "--tests", "/abs"]);
    assert_usage_error(&["coverage", "--path", ".", "--lcov", "a", "--tests", "../x"]);
    assert_usage_error(&["coverage", "--path", ".", "--lcov", "a", "--tests", ""]);
    let bad = invalid_text_arg("", "");
    let out = Command::new(env!("CARGO_BIN_EXE_osavul"))
        .args(["coverage"])
        .arg(bad)
        .args(["--lcov", "a"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn coverage_local_directory_without_git_and_option_forms() {
    let dir = local_dir("cov-local");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("test")).unwrap();
    fs::write(dir.join("src/a.ts"), COV_SRC).unwrap();
    fs::write(dir.join("test/t.ts"), COV_SRC).unwrap();
    fs::create_dir_all(dir.join("reports")).unwrap();
    // Відносний SF шукається від теки звіту, потім від кореня.
    fs::write(dir.join("reports/one.info"), cov_lcov("src/a.ts")).unwrap();
    fs::write(
        dir.join("reports/two.info"),
        "SF:test/t.ts\nDA:99,1\nend_of_record\n",
    )
    .unwrap();
    let args = [
        "coverage",
        "--path",
        ".",
        "--tests",
        "test",
        "--lcov",
        "reports/one.info",
        "--lcov",
        "reports/two.info",
        "--tests",
    ];
    assert_fatal(&local_run(&dir, &args, false));
    let out = local_run(&dir, &args[..9], false);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert!(v["sha"].is_null());
    assert_eq!(v["scope"]["input"], "directory");
    assert_eq!(v["methodologies"][0]["id"], "ts-coverage");
    let files = v["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["path"], "src/a.ts");
    assert_eq!(files[0]["inReport"], true);
    assert_eq!(files[0]["linesToCover"], 4);
    assert_eq!(files[0]["uncoveredLines"], 1);
    assert_eq!(files[0]["conditionsToCover"], 2);
    assert_eq!(files[0]["uncoveredConditions"], 1);
    assert_eq!(v["total"]["coverage"], 66.7);
    // Порядок опцій довільний, повтори --tests об'єднуються.
    let reordered = local_run(
        &dir,
        &[
            "coverage",
            "--path",
            ".",
            "--lcov",
            "reports/two.info",
            "--tests",
            "x",
            "--lcov",
            "reports/one.info",
            "--tests",
            "test",
        ],
        false,
    );
    assert_eq!(reordered.stdout, out.stdout);
}

#[test]
fn coverage_zero_is_complete_and_defects_are_incomplete() {
    let dir = local_dir("cov-codes");
    fs::write(dir.join("a.ts"), COV_SRC).unwrap();
    fs::write(dir.join("b.ts"), b"function (\n").unwrap();
    fs::write(dir.join("zero.info"), "SF:a.ts\nDA:1,0\nend_of_record\n").unwrap();
    let out = local_run(
        &dir,
        &[
            "coverage",
            "--path",
            ".",
            "--lcov",
            "zero.info",
            "--tests",
            "b.ts",
        ],
        false,
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert_eq!(json_of(&out)["total"]["coverage"], 0.0);

    let out = local_run(
        &dir,
        &["coverage", "--path", ".", "--lcov", "zero.info"],
        false,
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    assert!(v["total"].is_null());
    assert_eq!(v["files"][1]["error"], "syntax-error");
    assert_eq!(v["files"][0]["linesToCover"], 1);

    // Відсутній LCOV після справного — фатальна помилка.
    assert_fatal(&local_run(
        &dir,
        &[
            "coverage",
            "--path",
            ".",
            "--lcov",
            "zero.info",
            "--lcov",
            "missing.info",
        ],
        false,
    ));
    assert_fatal(&local_run(
        &dir,
        &["coverage", "--path", "a.ts", "--lcov", "zero.info"],
        false,
    ));
    assert_fatal(&local_run(
        &dir,
        &["coverage", "--path", "none", "--lcov", "zero.info"],
        false,
    ));
}

#[test]
fn coverage_lcov_resolves_from_cwd_and_report_dir() {
    let dir = local_dir("cov-dirs");
    fs::create_dir_all(dir.join("pkg/reports")).unwrap();
    fs::write(dir.join("pkg/a.ts"), COV_SRC).unwrap();
    fs::write(dir.join("pkg/reports/r.info"), cov_lcov("a.ts")).unwrap();
    // Шлях LCOV — від поточної теки; SF — від теки звіту та її батьків.
    let out = local_run(
        &dir,
        &["coverage", "--path", ".", "--lcov", "pkg/reports/r.info"],
        false,
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(json_of(&out)["files"][0]["inReport"], true);
    // Корінь, що є посиланням, розіменовується. Створення посилань на Windows потребує прав,
    // тому цей підсценарій локально там не перевіряється.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("pkg", dir.join("link")).unwrap();
        let out = local_run(
            &dir,
            &["coverage", "--path", "link", "--lcov", "pkg/reports/r.info"],
            false,
        );
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(json_of(&out)["files"][0]["path"], "a.ts");
    }
}

#[test]
fn coverage_unreadable_main_file_is_incomplete_with_good_neighbours() {
    let dir = local_dir("cov-unreadable");
    fs::write(dir.join("a.ts"), COV_SRC).unwrap();
    fs::write(dir.join("b.ts"), COV_SRC).unwrap();
    fs::write(dir.join("r.info"), cov_lcov("a.ts")).unwrap();
    #[cfg(unix)]
    for f in ["a.ts", "b.ts", "r.info"] {
        set_mode(&dir.join(f), 0o644);
    }
    let args = ["coverage", "--path", ".", "--lcov", "r.info"];
    let control = local_run(&dir, &args, true);
    assert_eq!(
        control.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&control.stderr)
    );
    assert!(json_of(&control)["files"][1]["error"].is_null());
    let _denied = ReadDenied::new(&dir.join("b.ts"));
    let out = local_run(&dir, &args, true);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["files"][0]["linesToCover"], 4);
    assert_eq!(v["files"][1]["path"], "b.ts");
    assert_eq!(v["files"][1]["error"], "read-error");
}

#[test]
fn coverage_unreadable_lcov_is_fatal() {
    let dir = local_dir("cov-lcov-denied");
    fs::write(dir.join("a.ts"), COV_SRC).unwrap();
    fs::write(dir.join("ok.info"), cov_lcov("a.ts")).unwrap();
    fs::write(dir.join("no.info"), cov_lcov("a.ts")).unwrap();
    #[cfg(unix)]
    for f in ["a.ts", "ok.info", "no.info"] {
        set_mode(&dir.join(f), 0o644);
    }
    let args = [
        "coverage", "--path", ".", "--lcov", "ok.info", "--lcov", "no.info",
    ];
    let control = local_run(&dir, &args, true);
    assert_ne!(control.status.code(), Some(2));
    let _denied = ReadDenied::new(&dir.join("no.info"));
    let out = local_run(&dir, &args, true);
    assert_fatal(&out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("LCOV") && err.contains("no.info"), "{err}");
}

#[test]
fn coverage_old_commit_from_subdirectory_with_absolute_sf() {
    let repo = Repo::new("cov-commit");
    repo.write("src/gone.ts", COV_SRC);
    repo.write("src/deep/keep.ts", COV_SRC);
    repo.write("target/gen.rs", b"fn gen() {}\n");
    let old = repo.commit("one");
    fs::remove_file(repo.root.join("src/gone.ts")).unwrap();
    repo.write("src/deep/keep.ts", b"const changed = 1;\n");
    repo.commit("two");

    let reports = repo.home.join("outside");
    fs::create_dir_all(&reports).unwrap();
    let lcov = format!(
        "{}{}",
        cov_lcov(repo.root.join("src/gone.ts").to_str().unwrap()),
        "SF:/elsewhere/x.js\nDA:999,1\nend_of_record\n"
    ) + "SF:target/gen.rs\nDA:1,1\nend_of_record\n";
    fs::write(reports.join("r.info"), lcov).unwrap();
    let cwd = repo.root.join("src/deep");
    let out = repo.run(
        &cwd,
        &[
            "coverage",
            &old[..10],
            "--lcov",
            reports.join("r.info").to_str().unwrap(),
        ],
    );
    // Підтримуваний суфікс без збігу з інвентарем — `unresolved`, звіт неповний.
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    assert_eq!(v["unresolved"][0]["path"], "/elsewhere/x.js");
    assert_eq!(v["sha"], old.as_str());
    assert_eq!(v["scope"]["input"], "git-tree");
    assert_eq!(v["files"][0]["path"], "src/deep/keep.ts");
    assert_eq!(v["files"][0]["inReport"], false);
    assert_eq!(v["files"][1]["path"], "src/gone.ts");
    assert_eq!(v["files"][1]["inReport"], true);
    assert_eq!(v["files"][1]["linesToCover"], 4);
    assert_eq!(v["files"][2]["path"], "target/gen.rs");
    assert_eq!(v["files"][2]["inReport"], true);

    let bad = repo.run(
        &cwd,
        &[
            "coverage",
            "nope",
            "--lcov",
            reports.join("r.info").to_str().unwrap(),
        ],
    );
    assert_fatal(&bad);
    let outside = outside_dir(&repo.home, &repo.home, "plain");
    let mut cmd = outside_command(env!("CARGO_BIN_EXE_osavul"), &outside, &repo.home);
    cmd.args([
        "coverage",
        "HEAD",
        "--lcov",
        reports.join("r.info").to_str().unwrap(),
    ]);
    assert_fatal(&cmd.output().unwrap());
}

#[test]
fn coverage_bare_repository_resolves_sf_against_git_dir() {
    let repo = Repo::new("cov-bare");
    repo.write("a.ts", COV_SRC);
    repo.commit("one");
    let bare = repo.home.join("bare.git");
    repo.git(&[
        "clone",
        "-q",
        "--bare",
        repo.root.to_str().unwrap(),
        bare.to_str().unwrap(),
    ]);
    let canon = fs::canonicalize(&bare).unwrap();
    let report = repo.home.join("bare.info");
    fs::write(&report, cov_lcov(canon.join("a.ts").to_str().unwrap())).unwrap();
    let out = repo.run(
        &bare,
        &["coverage", "HEAD", "--lcov", report.to_str().unwrap()],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json_of(&out);
    assert_eq!(v["files"][0]["inReport"], true);
    assert_eq!(v["files"][0]["linesToCover"], 4);
}

// --- `check` на теках: інвентар, шляхи, часткові результати ---

fn write_at(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

const EMPTY: &str = "#[test]\nfn a() {}\n";

// Виявляє хибне написання шляху теки, порядок за байтами шляху та пропуск вкладених тек.
#[test]
fn directory_report_uses_argument_spelling_order_and_skips_excluded() {
    let dir = local_dir("check-dir");
    write_at(&dir, "b.rs", EMPTY);
    write_at(&dir, "a/z.rs", &format!("\n\n{EMPTY}{EMPTY}"));
    write_at(&dir, "a.rs", EMPTY);
    write_at(&dir, "target/t.rs", EMPTY);
    write_at(&dir, "x/node_modules/n.rs", EMPTY);
    write_at(&dir, "notes.txt", "not rust (");
    for arg in [".", "./"] {
        let first = run_in(Some(&dir), &["check", arg]);
        let second = run_in(Some(&dir), &["check", arg]);
        assert_eq!(first.stdout, second.stdout);
        assert_eq!(first.status.code(), Some(1));
        assert!(first.stderr.is_empty());
        let text = String::from_utf8(first.stdout).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let prefix = "./";
        assert_eq!(lines.len(), 4, "{text}");
        assert!(lines[0].starts_with(&format!("{prefix}a.rs:2: empty-test: ")));
        assert!(lines[1].starts_with(&format!("{prefix}a/z.rs:")));
        assert!(lines[3].starts_with(&format!("{prefix}b.rs:2: ")));
        assert!(text.ends_with(&format!("{MSG}\n")));
        assert!(!text.contains("target") && !text.contains("node_modules"));
    }
}

#[test]
fn directory_without_supported_files_is_clean_and_missing_path_is_error() {
    let dir = local_dir("check-empty");
    write_at(&dir, "readme.txt", "x");
    let out = run_in(Some(&dir), &["check", "."]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    assert_check_error(&["check", dir.join("missing").to_str().unwrap()]);
}

const SKIP_LINE: &str = "osavul: пропущено файлів коду без підтримки: .py 2, .sh 1\n";

#[test]
fn check_directory_reports_skipped_code_on_stderr_only() {
    let dir = local_dir("check-skipped");
    write_at(&dir, "b.sh", "echo\n");
    write_at(&dir, "a.py", "x\n");
    write_at(&dir, "z/c.py", "x\n");
    write_at(&dir, "target/t.py", "x\n");
    write_at(&dir, "notes.md", "# doc\n");
    write_at(&dir, "UP.PY", "x\n");
    let first = run_in(Some(&dir), &["check", "."]);
    let second = run_in(Some(&dir), &["check", "."]);
    assert_eq!(first.status.code(), Some(0));
    assert!(first.stdout.is_empty());
    assert_eq!(String::from_utf8(first.stderr.clone()).unwrap(), SKIP_LINE);
    assert_eq!(
        (&first.stdout, &first.stderr),
        (&second.stdout, &second.stderr)
    );

    write_at(&dir, "a.rs", EMPTY);
    let out = run_in(Some(&dir), &["check", "."]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("./a.rs:2: empty-test: {MSG}\n")
    );
    assert_eq!(String::from_utf8(out.stderr).unwrap(), SKIP_LINE);
}

#[test]
fn check_summary_follows_file_diagnostics_and_error_wins() {
    let dir = local_dir("check-skipped-error");
    write_at(&dir, "a_broken.rs", "fn b() { let x = (1 +); }\n");
    write_at(&dir, "b.ts", "it('a', () => {});\n");
    write_at(&dir, "c.go", "package c\n");
    let out = run_in(Some(&dir), &["check", "."]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("./b.ts:1: empty-test: {MSG}\n")
    );
    let stderr = String::from_utf8(out.stderr).unwrap();
    let diag = stderr.find("./a_broken.rs").expect(&stderr);
    let summary = stderr
        .find("пропущено файлів коду без підтримки: .go 1\n")
        .expect(&stderr);
    assert!(diag < summary, "{stderr}");
}

#[test]
fn check_explicit_unsupported_file_names_suffix_and_missing_differs() {
    let dir = local_dir("check-explicit");
    write_at(&dir, "a.py", "x\n");
    write_at(&dir, "a.txt", "x\n");
    let run_check = |arg: &str| run_in(Some(&dir), &["check", arg]);
    let py = run_check("a.py");
    assert_eq!(py.status.code(), Some(2));
    assert!(py.stdout.is_empty());
    assert_eq!(
        String::from_utf8(py.stderr).unwrap(),
        "osavul: a.py: файл коду без підтримки цією командою: .py 1\n"
    );
    let txt = run_check("a.txt");
    assert_eq!(txt.status.code(), Some(2));
    let txt_err = String::from_utf8(txt.stderr).unwrap();
    assert!(txt_err.contains("підтримуються лише суфікси") && !txt_err.contains("без підтримки"));
    let gone = run_check("gone.py");
    assert_eq!(gone.status.code(), Some(2));
    assert!(
        String::from_utf8(gone.stderr)
            .unwrap()
            .contains("шлях не існує")
    );
}

// Виявляє перетворення аргументу `check` на UTF-8 до визначення суфікса.
#[cfg(target_os = "linux")]
#[test]
fn check_native_argument_keeps_non_utf8_bytes() {
    use std::os::unix::ffi::OsStringExt;
    let dir = local_dir("check-native");
    let mut name = b"\xff".to_vec();
    name.extend_from_slice(b".py");
    let path = dir.join(std::ffi::OsString::from_vec(name));
    fs::write(&path, b"x\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_osavul"))
        .arg("check")
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("без підтримки цією командою: .py 1"),
        "{stderr}"
    );
}

#[test]
fn broken_file_is_reported_while_neighbour_findings_are_printed() {
    let dir = local_dir("check-partial");
    write_at(
        &dir,
        "a_broken.rs",
        "#[test]\nfn a() {}\nfn b() { let x = (1 +); }\n",
    );
    write_at(&dir, "b_good.rs", EMPTY);
    let out = run_in(Some(&dir), &["check", "."]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("./b_good.rs:2: empty-test: {MSG}\n")
    );
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("./a_broken.rs"), "{stderr}");
    assert!(!stderr.contains("b_good"), "{stderr}");
    // Очікуваний канал береться з кореневого конфігу незалежно від коду бінарника.
    let config =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/rust-toolchain.toml"))
            .unwrap();
    let channel = config
        .lines()
        .find_map(|l| l.trim().strip_prefix("channel"))
        .and_then(|l| l.split('"').nth(1))
        .expect("channel у rust-toolchain.toml");
    assert!(!channel.is_empty());
    let diag = stderr
        .lines()
        .find(|l| l.contains("./a_broken.rs"))
        .unwrap();
    let after = &stderr[stderr.find(diag).unwrap()..];
    assert!(after.contains(&format!("rustc {channel} ")), "{stderr}");
}

#[cfg(unix)]
#[test]
fn unreadable_file_is_reported_and_neighbours_still_checked() {
    let dir = local_dir("check-denied");
    write_at(&dir, "a.rs", EMPTY);
    write_at(&dir, "b.rs", EMPTY);
    // Потрібен справжній rustc у PATH для b.rs, тож запуск не звужується до іншого користувача;
    // від root заборона читання не діє, тож тест там нічого не доводить і пропускається.
    if is_root() {
        return;
    }
    let _denied = ReadDenied::new(&dir.join("a.rs"));
    let out = run_in(Some(&dir), &["check", "."]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("./b.rs:2: empty-test: {MSG}\n")
    );
    assert!(String::from_utf8(out.stderr).unwrap().contains("./a.rs"));
}

// Для `.rs` потрібен rustc: без нього файл — помилка (код 2), а теку без `.rs` він не зачіпає.
#[test]
fn missing_rustc_fails_rust_files_only() {
    let dir = local_dir("check-norustc");
    write_at(&dir, "a.rs", EMPTY);
    let out = local_run(&dir, &["check", "a.rs"], false);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().contains("a.rs"));
}

#[cfg(unix)]
#[test]
fn directory_with_unprintable_nested_name_fails_only_that_file() {
    let dir = local_dir("check-lf");
    write_at(&dir, "a\nb.rs", EMPTY);
    write_at(&dir, "c.rs", EMPTY);
    let out = run_in(Some(&dir), &["check", "."]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("./c.rs:2: empty-test: {MSG}\n")
    );
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("\"./a\\nb.rs\""), "{err}");
    assert!(err.contains("один запис"), "{err}");
}

#[cfg(target_os = "linux")]
#[test]
fn nested_non_utf8_name_is_printed_as_raw_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let dir = local_dir("check-raw");
    let name = std::ffi::OsStr::from_bytes(b"\xff.rs");
    fs::write(dir.join(name), EMPTY).unwrap();
    let out = run_in(Some(&dir), &["check", "."]);
    assert_eq!(out.status.code(), Some(1));
    let mut expected = b"./\xff.rs:2: empty-test: ".to_vec();
    expected.extend_from_slice(format!("{MSG}\n").as_bytes());
    assert_eq!(out.stdout, expected);
}

#[test]
fn check_stdout_write_failure_is_fatal() {
    let path = temp_file("pipe.rs", EMPTY.as_bytes());
    let p = path.to_str().unwrap();
    let ok = run(&["check", p]);
    assert_eq!(ok.status.code(), Some(1));
    assert!(!ok.stdout.is_empty());

    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["check", p]).stdout(writer);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("не вдалося записати звіт"), "{stderr}");
}

// Виявляє зсув позицій чи форматів між мовами: змішана тека, обидва написання кореня, порядок,
// кратність на одному рядку й байтова повторюваність.
#[test]
fn mixed_directory_prints_both_languages_in_order() {
    let dir = local_dir("check-mixed");
    write_at(
        &dir,
        "b.ts",
        "it('a', () => {});\nit('b', () => {}); test('c', () => {});\n",
    );
    write_at(&dir, "a.rs", &format!("\n\n{EMPTY}{EMPTY}"));
    write_at(&dir, "types.d.ts", "declare function f(): void;\n");
    write_at(
        &dir,
        "c.tsx",
        "it('a', () => {});\ntest('b', () => { render(<App/>); });\nit('c', () => <App/>);\n",
    );
    write_at(&dir, "d_upper.TSX", "it('a', () => {});\n");
    write_at(&dir, "target/t.ts", "it('a', () => {});\n");
    write_at(&dir, "target/t.tsx", "it('a', () => {});\n");
    write_at(&dir, "z/node_modules/n.ts", "it('a', () => {});\n");
    write_at(&dir, "n.txt", "it('a', () => {});\n");
    let sibling = format!("../{}", dir.file_name().unwrap().to_str().unwrap());
    let sibling_prefix = format!("{sibling}/");
    for (arg, prefix) in [
        (".", "./"),
        ("./", "./"),
        (sibling.as_str(), sibling_prefix.as_str()),
    ] {
        let first = run_in(Some(&dir), &["check", arg]);
        let second = run_in(Some(&dir), &["check", arg]);
        assert_eq!(first.stdout, second.stdout);
        assert_eq!(first.status.code(), Some(1));
        assert!(first.stderr.is_empty());
        let expected = format!(
            "{prefix}a.rs:4: empty-test: {MSG}\n{prefix}a.rs:6: empty-test: {MSG}\n\
             {prefix}b.ts:1: empty-test: {MSG}\n{prefix}b.ts:2: empty-test: {MSG}\n\
             {prefix}b.ts:2: empty-test: {MSG}\n{prefix}c.tsx:1: empty-test: {MSG}\n"
        );
        assert_eq!(String::from_utf8(first.stdout).unwrap(), expected, "{arg}");
    }
    let out = run_in(Some(&dir), &["check", "./b.ts"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        out.stdout
            .starts_with(format!("./b.ts:1: empty-test: {MSG}\n").as_bytes())
    );
    let out = run_in(Some(&dir), &["check", "./c.tsx"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("./c.tsx:1: empty-test: {MSG}\n")
    );
    assert!(out.stderr.is_empty());
    let out = run_in(Some(&dir), &["check", "./d_upper.TSX"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(".ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs, .rs"),
        "{stderr}"
    );
}

// Виявляє часткову перевірку TypeScript: пізня діагностика відкидає й раніші знахідки файла.
#[test]
fn broken_typescript_is_rejected_whole_while_neighbour_is_printed() {
    let dir = local_dir("check-ts-partial");
    write_at(&dir, "a_broken.ts", "it('a', () => {});\nlet x = ;\n");
    write_at(&dir, "b_good.ts", "it('a', () => {});\n");
    let out = local_run(&dir, &["check", "."], false);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("./b_good.ts:1: empty-test: {MSG}\n")
    );
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("./a_broken.ts") && stderr.contains("syntax-error"),
        "{stderr}"
    );
    assert!(!stderr.contains("b_good"), "{stderr}");
    let single = run_in(Some(&dir), &["check", "a_broken.ts"]);
    assert_eq!(single.status.code(), Some(2));
    assert!(single.stdout.is_empty());
}

#[test]
fn declaration_file_is_accepted() {
    let dir = local_dir("check-dts");
    write_at(&dir, "a.d.ts", "declare function f(): void;\n");
    let out = run_in(Some(&dir), &["check", "a.d.ts"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
}

#[cfg(unix)]
#[test]
fn unreadable_typescript_keeps_neighbour_result() {
    if is_root() {
        return;
    }
    let dir = local_dir("check-ts-denied");
    write_at(&dir, "a.ts", "it('a', () => {});\n");
    write_at(&dir, "b.ts", "it('a', () => {});\n");
    let _denied = ReadDenied::new(&dir.join("a.ts"));
    let out = local_run(&dir, &["check", "."], false);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("./b.ts:1: empty-test: {MSG}\n")
    );
    assert!(String::from_utf8(out.stderr).unwrap().contains("./a.ts"));
}

// TypeScript не потребує rustc (порожній PATH, без Git); щойно відібрано `.rs` — помилка файла.
#[test]
fn rustc_is_needed_only_when_rust_files_are_selected() {
    let dir = local_dir("check-ts-norustc");
    write_at(&dir, "a.ts", "it('a', () => {});\n");
    let ts_only = local_run(&dir, &["check", "."], false);
    assert_eq!(ts_only.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(ts_only.stdout.clone()).unwrap(),
        format!("./a.ts:1: empty-test: {MSG}\n")
    );
    assert!(ts_only.stderr.is_empty());
    write_at(&dir, "b.rs", EMPTY);
    let both = local_run(&dir, &["check", "."], false);
    assert_eq!(both.status.code(), Some(2));
    assert_eq!(both.stdout, ts_only.stdout);
    assert!(String::from_utf8(both.stderr).unwrap().contains("./b.rs"));
}

#[test]
fn corpus_checker_accepts_full_corpus_and_detects_missing_file() {
    let tmp =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("corpus-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let bin = tmp.join("check_corpus");
    let built = Command::new("rustc")
        .args(["tests/fixtures/check_corpus.rs", "-o"])
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let corpus = "tests/fixtures/empty-test";
    assert!(Command::new(&bin).arg(corpus).status().unwrap().success());
    let copy = tmp.join("copy");
    fs::create_dir_all(&copy).unwrap();
    for e in fs::read_dir(corpus).unwrap() {
        let e = e.unwrap();
        if e.file_name() != "ts_comment_only_clean.ts" {
            fs::copy(e.path(), copy.join(e.file_name())).unwrap();
        }
    }
    let out = Command::new(&bin).arg(&copy).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("ts_comment_only_clean.ts"));
}

const EMPTY_TS: &str = "describe('x', () => {\n  it('a', () => {});\n});\n";
const FULL_TS: &str = "describe('x', () => {\n  it('a', () => { expect(1).toBe(1); });\n});\n";

fn gate(repo: &Repo, dir: &Path, base: &str, rev: &str) -> Output {
    repo.run(dir, &["gate", base, rev])
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

#[test]
fn gate_new_empty_test_fails_and_lists_all_findings_of_grown_file() {
    let repo = Repo::new("gate-empty");
    repo.write("src/a.test.ts", EMPTY_TS.as_bytes());
    repo.write("src/ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write(
        "src/a.test.ts",
        format!("{EMPTY_TS}it('b', () => {{}});\n").as_bytes(),
    );
    let rev = repo.commit("worse");
    let out = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty());
    let expected = "empty-test: не пройдено: було 1, стало 2\n\
        src/a.test.ts:2: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n\
        src/a.test.ts:4: empty-test: тест порожній: напишіть перевірку в тілі тесту або видаліть його\n\
        duplication: пройдено: було 0, стало 0\n\
        gate: не пройдено\n";
    assert_eq!(stdout_of(&out), expected);
    assert_eq!(gate(&repo, &repo.root, &base, &rev).stdout, out.stdout);
}

#[test]
fn gate_steady_debt_compensation_and_rename_pass() {
    let repo = Repo::new("gate-pass");
    repo.write("a.test.ts", EMPTY_TS.as_bytes());
    repo.write("b.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    let same = gate(&repo, &repo.root, &base, &base);
    assert_eq!(same.status.code(), Some(0));
    assert_eq!(
        stdout_of(&same),
        "empty-test: пройдено: було 1, стало 1\nduplication: пройдено: було 0, стало 0\ngate: пройдено\n"
    );
    repo.git(&["mv", "a.test.ts", "c.test.ts"]);
    let renamed = repo.commit("rename");
    assert_eq!(
        gate(&repo, &repo.root, &base, &renamed).status.code(),
        Some(0)
    );
    // Виправлена в одному файлі знахідка компенсує нову в іншому.
    repo.write("c.test.ts", FULL_TS.as_bytes());
    repo.write("b.test.ts", EMPTY_TS.as_bytes());
    let swapped = repo.commit("swap");
    let out = gate(&repo, &repo.root, &base, &swapped);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_of(&out).contains("empty-test: пройдено: було 1, стало 1\n"));
}

#[test]
fn gate_duplication_growth_shows_partner_and_skips_unrelated_groups() {
    let repo = Repo::new("gate-dup");
    let other = DUP_BLOCK
        .replace("const x", "const xx")
        .replace("x +", "xx +");
    repo.write("a.ts", DUP_BLOCK.as_bytes());
    repo.write("b.ts", other.as_bytes());
    repo.write("c.ts", other.as_bytes());
    let base = repo.commit("base");
    repo.write("d.ts", DUP_BLOCK.as_bytes());
    let rev = repo.commit("more dup");
    let out = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(out.status.code(), Some(1), "{}", stdout_of(&out));
    let text = stdout_of(&out);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "empty-test: пройдено: було 0, стало 0");
    assert!(lines[1].starts_with("duplication: не пройдено: було "));
    assert_eq!(lines[2], "a.ts:1-15: duplication: група 1");
    assert_eq!(lines[3], "d.ts:1-15: duplication: група 1");
    assert_eq!(lines.len(), 5, "{text}");
    assert_eq!(lines[4], "gate: не пройдено");
}

#[test]
fn gate_improvement_of_one_condition_does_not_offset_another() {
    let repo = Repo::new("gate-mixed");
    repo.write("a.ts", DUP_BLOCK.as_bytes());
    repo.write("b.ts", DUP_BLOCK.as_bytes());
    let base = repo.commit("base");
    repo.write("a.ts", b"function a() {}\n");
    repo.write("t.test.ts", EMPTY_TS.as_bytes());
    let rev = repo.commit("mixed");
    let out = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout_of(&out);
    assert!(text.contains("empty-test: не пройдено: було 0, стало 1\n"));
    assert!(text.contains("duplication: пройдено: було 30, стало 0\n"));
}

#[test]
fn gate_reads_commits_only_from_any_subdirectory_with_tag_and_unrelated_base() {
    let repo = Repo::new("gate-isolation");
    repo.write("sub/a.test.ts", EMPTY_TS.as_bytes());
    let base = repo.commit("base");
    repo.git(&["tag", "-a", "-m", "t", "v1", "HEAD"]);
    repo.git(&["checkout", "-q", "--orphan", "other"]);
    repo.write("n.test.ts", FULL_TS.as_bytes());
    repo.git(&["rm", "-rq", "--cached", "."]);
    repo.git(&["add", "n.test.ts"]);
    repo.git(&["commit", "-q", "-m", "orphan"]);
    let rev = repo.git(&["rev-parse", "HEAD"]);
    let expected = gate(&repo, &repo.root, "v1", &rev);
    assert_eq!(expected.status.code(), Some(0));
    // Індекс, диск і невідстежувані файли не впливають.
    repo.write("n.test.ts", EMPTY_TS.as_bytes());
    repo.write("untracked.test.ts", EMPTY_TS.as_bytes());
    repo.git(&["add", "n.test.ts"]);
    repo.write("n.test.ts", EMPTY_TS.as_bytes());
    let sub = repo.root.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let again = gate(&repo, &sub, "v1", &rev);
    assert_eq!(again.status.code(), Some(0));
    assert_eq!(again.stdout, expected.stdout);
    assert!(stdout_of(&again).starts_with("empty-test: пройдено: було 1, стало 0\n"));
    assert_eq!(gate(&repo, &repo.root, &base, &base).status.code(), Some(0));
}

#[test]
fn gate_selection_skips_links_gitlinks_and_excluded_directories() {
    let repo = Repo::new("gate-select");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("node_modules/x.test.ts", EMPTY_TS.as_bytes());
    repo.write("target/t.test.ts", EMPTY_TS.as_bytes());
    repo.write("deep/.git/g.test.ts", EMPTY_TS.as_bytes());
    repo.write("real.test.ts", EMPTY_TS.as_bytes());
    let oid = repo.git(&["hash-object", "-w", "real.test.ts"]);
    fs::remove_file(repo.root.join("real.test.ts")).unwrap();
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{oid},link.test.ts"),
    ]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,sub.test.ts",
    ]);
    repo.git(&["add", "-f", "node_modules", "target", "deep"]);
    let rev = repo.commit("noise");
    let out = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout_of(&out).starts_with("empty-test: пройдено: було 0, стало 0\n"));
}

#[test]
fn gate_broken_file_or_bad_revision_is_fatal_with_all_reasons() {
    let repo = Repo::new("gate-fatal");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("t.test.ts", EMPTY_TS.as_bytes());
    repo.write("bad1.ts", b"function (");
    repo.write("bad2.ts", b"const = ;");
    write_newline_name(&repo);
    let rev = repo.commit("broken");
    let out = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    for name in ["bad1.ts", "bad2.ts"]
        .into_iter()
        .chain(cfg!(unix).then_some("odd"))
    {
        assert!(err.contains("ревізія: ") && err.contains(name), "{err}");
    }
    let unknown = gate(&repo, &repo.root, &base, "no-such-rev");
    assert_eq!(unknown.status.code(), Some(2));
    assert!(unknown.stdout.is_empty());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("ревізія"));
}

#[test]
fn gate_stdout_write_failure_is_fatal() {
    let repo = Repo::new("gate-write");
    repo.write("a.test.ts", EMPTY_TS.as_bytes());
    let sha = repo.commit("one");
    let run = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        cmd.args(["gate", &sha, &sha]).current_dir(&repo.root);
        isolate(&mut cmd, &repo.home);
        cmd
    };
    let ok = run().output().unwrap();
    assert_eq!(ok.status.code(), Some(0));
    assert!(!ok.stdout.is_empty());
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut cmd = run();
    cmd.stdout(writer);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("не вдалося записати звіт: "), "{stderr}");
}

/// Файл із переведенням рядка в імені: звіт мусить узяти таке ім'я в лапки. Windows його не створює.
fn write_newline_name(repo: &Repo) {
    if cfg!(unix) {
        repo.write("odd\nname.ts", b"let a = 1;\n");
    }
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Знищує loose-об'єкт blob, щоб файл став непрочитаним у цьому коміті.
fn destroy_blob(repo: &Repo, path: &str, rev: &str) {
    let oid = repo.git(&["rev-parse", &format!("{rev}:{path}")]);
    let obj = repo.loose_object(&oid);
    make_writable(&obj);
    fs::remove_file(obj).unwrap();
}

#[test]
fn gate_fixing_broken_base_file_passes_with_base_warning() {
    let repo = Repo::new("gate-fix-base");
    repo.write("broken.ts", b"function (");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("broken.ts", b"function f() {}\n");
    let rev = repo.commit("fix");
    let out = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert_eq!(
        stdout_of(&out),
        "empty-test: пройдено: було 0, стало 0\nduplication: пройдено: було 0, стало 0\ngate: пройдено\n"
    );
    let err = stderr_of(&out);
    assert!(err.contains("база") && err.contains("broken.ts"), "{err}");
    // Зламаний файл у ревізії — завжди 2.
    assert_eq!(gate(&repo, &repo.root, &rev, &base).status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn gate_base_warning_write_failure_is_fatal() {
    let repo = Repo::new("gate-warn-full");
    repo.write("broken.ts", b"function (");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("broken.ts", b"function f() {}\n");
    let rev = repo.commit("fix");
    let control = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(control.status.code(), Some(0), "{}", stderr_of(&control));
    assert!(stderr_of(&control).contains("broken.ts"));

    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["gate", &base, &rev])
        .current_dir(&repo.root)
        .stderr(full);
    isolate(&mut cmd, &repo.home);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn gate_partial_base_keeps_known_duplication_sum() {
    let repo = Repo::new("gate-partial-base");
    repo.write("a.ts", DUP_BLOCK.as_bytes());
    repo.write("b.ts", DUP_BLOCK.as_bytes());
    repo.write("c.ts", b"function (");
    let base = repo.commit("base");
    repo.write("c.ts", b"function c() {}\n");
    let fixed = repo.commit("fix");
    let out = gate(&repo, &repo.root, &base, &fixed);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert!(stdout_of(&out).contains("duplication: пройдено: було 30, стало 30\n"));
    assert!(stderr_of(&out).contains("c.ts"));

    // Відсутній blob бази: відома сума лишається, погіршення проти неї дає 1 із місцями.
    repo.write("d.ts", DUP_BLOCK.as_bytes());
    repo.write("c.ts", b"function c() {}\n");
    let worse = repo.commit("worse");
    destroy_blob(&repo, "c.ts", &base);
    let out = gate(&repo, &repo.root, &base, &worse);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("duplication: не пройдено: було 30, стало 45\n"),
        "{text}"
    );
    assert!(text.contains("d.ts:1-15: duplication: група 1\n"), "{text}");
    assert!(stderr_of(&out).contains("c.ts"));
}

#[test]
fn gate_target_errors_beat_violation_and_name_every_file_with_base_warning() {
    let repo = Repo::new("gate-target-errors");
    repo.write("broken.ts", b"function (");
    let base = repo.commit("base");
    repo.write("t.test.ts", EMPTY_TS.as_bytes());
    repo.write("bad1.ts", b"const = ;");
    repo.write("bad2.ts", b"function (");
    write_newline_name(&repo);
    let rev = repo.commit("worse");
    let out = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = stderr_of(&out);
    assert!(err.contains("попередження: база: broken.ts"), "{err}");
    let odd = cfg!(unix).then_some("ревізія: \"odd");
    for name in ["ревізія: bad1.ts", "ревізія: bad2.ts"]
        .into_iter()
        .chain(odd)
    {
        assert!(err.contains(name), "{err}");
    }
}

#[test]
fn gate_fatal_target_error_keeps_skip_summaries_in_both_forms() {
    let repo = Repo::new("gate-fatal-keeps-skips");
    repo.write("base.py", b"x = 1\n");
    let base = repo.commit("base");
    repo.write("target.tf", b"a = 1\n");
    repo.write("broken.ts", b"function (");
    let rev = repo.commit("target");
    let by_rev = gate(&repo, &repo.root, &base, &rev);
    let by_path = gate_path(&repo, &repo.root, &base, ".");
    for out in [by_rev, by_path] {
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        let err = stderr_of(&out);
        assert!(err.contains("broken.ts"), "{err}");
        for line in [
            "база: empty-test: пропущено файлів коду без підтримки: .py 1",
            "ціль: empty-test: пропущено файлів коду без підтримки: .py 1, .tf 1",
            "база: duplication: пропущено файлів коду без підтримки: .py 1",
            "ціль: duplication: пропущено файлів коду без підтримки: .py 1, .tf 1",
        ] {
            assert!(err.contains(line), "{line}\n{err}");
        }
    }
}

/// Запуск gate із PATH, де є лише Git: `rustc` недоступний, а Git справний.
#[cfg(unix)]
fn gate_without_rustc(repo: &Repo, base: &str, rev: &str) -> Output {
    gate_with_tools(repo, base, rev, None)
}

/// Те саме, але з підставним `rustc`-скриптом (текст сценарію `sh`).
#[cfg(unix)]
fn gate_with_tools(repo: &Repo, base: &str, rev: &str, rustc: Option<&str>) -> Output {
    let bin = repo.home.join(if rustc.is_some() {
        "git-fake"
    } else {
        "git-only"
    });
    fs::create_dir_all(&bin).unwrap();
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join("git"))
        .find(|p| p.is_file())
        .expect("git у PATH");
    let link = bin.join("git");
    if !link.exists() {
        std::os::unix::fs::symlink(git, link).unwrap();
    }
    if let Some(script) = rustc {
        let fake = bin.join("rustc");
        fs::write(&fake, format!("#!/bin/sh\n{script}\n")).unwrap();
        set_mode(&fake, 0o755);
    }
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["gate", base, rev]).current_dir(&repo.root);
    isolate(&mut cmd, &repo.home);
    cmd.env("PATH", &bin);
    cmd.output().unwrap()
}

/// Аварія `rustc` на файлі бази — збій інструмента: код 2, а не попередження й «пройдено».
#[cfg(unix)]
#[test]
fn gate_rustc_crash_on_base_file_is_fatal() {
    let repo = Repo::new("gate-rustc-crash");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    repo.write("gen.rs", b"// CRASH\nfn main() {}\n");
    let base = repo.commit("base");
    repo.git(&["rm", "-q", "gen.rs"]);
    let rev = repo.commit("drop");
    // Пробний текст проходить, текст із маркером валить процес сигналом.
    // У PATH лише вбудовані команди sh.
    let script = "while read -r l; do case $l in *CRASH*) kill -SEGV $$;; esac; done";
    let out = gate_with_tools(&repo, &base, &rev, Some(script));
    assert_eq!(out.status.code(), Some(2), "{}", stderr_of(&out));
    assert!(out.stdout.is_empty());
    assert!(stderr_of(&out).contains("rustc"), "{}", stderr_of(&out));
}

#[cfg(unix)]
#[test]
fn gate_without_rustc_still_reports_undecodable_rust_and_broken_files() {
    let repo = Repo::new("gate-norustc-decode");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("undecodable.rs", b"\xff\xfe");
    repo.write("broken.ts", b"function (");
    let rev = repo.commit("bad files");
    let out = gate_without_rustc(&repo, &base, &rev);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = stderr_of(&out);
    for part in ["rustc", "undecodable.rs", "broken.ts"] {
        assert!(err.contains(part), "{err}");
    }
}

#[cfg(unix)]
#[test]
fn gate_needs_rustc_only_when_rust_files_are_selected() {
    let repo = Repo::new("gate-rustc");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    repo.write("target/x.rs", b"fn main() {}\n");
    let ts_only = repo.commit("ts only");
    let out = gate_without_rustc(&repo, &ts_only, &ts_only);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));

    // Непридатний .rs під target не потрапляє в check, але є відмовою дублювання без rustc.
    repo.write("target/x.rs", b"fn main( {");
    let broken = repo.commit("broken target rs");
    let out = gate_without_rustc(&repo, &ts_only, &broken);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = stderr_of(&out);
    assert!(err.contains("ревізія: target/x.rs: syntax-error"), "{err}");
    assert!(!err.contains("rustc"), "{err}");

    // Єдиний .rs лише в базі, недекодований: rustc усе одно потрібен.
    repo.git(&["rm", "-rq", "target"]);
    repo.write("lib.rs", b"\xff\xfe");
    let base = repo.commit("bad rs");
    repo.git(&["rm", "-q", "lib.rs"]);
    let rev = repo.commit("removed rs");
    let out = gate_without_rustc(&repo, &base, &rev);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(stderr_of(&out).contains("rustc"), "{}", stderr_of(&out));

    let out = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert!(stderr_of(&out).contains("lib.rs"));
}

/// Дубль Rust на 12 рядків: контрольна форма звіту, `callee` розрізняє токени.
fn rs_dup(callee: &str) -> String {
    let body: String = (0..10)
        .map(|n| format!("    let v{n} = {callee}(a, b, c, \"x\");\n"))
        .collect();
    format!("fn f() {{\n{body}}}\n")
}

fn dup_total(repo: &Repo, rev: &str) -> u64 {
    let out = repo.run(&repo.root, &["duplication", rev]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    json_of(&out)["total"]["duplicatedLines"].as_u64().unwrap()
}

#[test]
fn gate_duplication_sums_both_languages_and_match_commit_reports() {
    let repo = Repo::new("gate-rust-sum");
    repo.write("a.ts", DUP_BLOCK.as_bytes());
    repo.write("b.ts", DUP_BLOCK.as_bytes());
    repo.write("r1.rs", rs_dup("g").as_bytes());
    let base = repo.commit("base");
    repo.write("r2.rs", rs_dup("g").as_bytes());
    let grown = repo.commit("rust growth");
    assert_eq!(
        (dup_total(&repo, &base), dup_total(&repo, &grown)),
        (30, 54)
    );
    let out = gate(&repo, &repo.root, &base, &grown);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("duplication: не пройдено: було 30, стало 54\n"),
        "{text}"
    );
    assert!(
        text.contains("r1.rs:1-12: duplication: група 1\nr2.rs:1-12: duplication: група 1\n"),
        "{text}"
    );
    assert!(!text.contains("a.ts:"), "{text}");

    // Менше дублів TypeScript компенсує зростання Rust.
    repo.git(&["rm", "-q", "b.ts"]);
    let swapped = repo.commit("ts dup removed");
    assert_eq!(dup_total(&repo, &swapped), 24);
    let out = gate(&repo, &repo.root, &base, &swapped);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert!(stdout_of(&out).contains("duplication: пройдено: було 30, стало 24\n"));
}

#[cfg(unix)]
#[test]
fn gate_counts_tracked_rust_under_target_and_duplicates_under_node_modules() {
    let repo = Repo::new("gate-target-nm");
    repo.write(".gitignore", b"target/\nnode_modules/\n");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("target/a.rs", rs_dup("g").as_bytes());
    repo.write("target/b.rs", rs_dup("g").as_bytes());
    repo.git(&["add", "-f", "target"]);
    let with_rs = repo.commit("tracked rust under target");
    // `.rs` лише для дублювання: rustc не потрібен.
    let out = gate_without_rustc(&repo, &base, &with_rs);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("duplication: не пройдено: було 0, стало 24\n"),
        "{text}"
    );
    assert!(
        text.contains("target/a.rs:1-12: duplication: група 1\n"),
        "{text}"
    );
    assert_eq!(dup_total(&repo, &with_rs), 24);

    repo.write("node_modules/p/a.ts", DUP_BLOCK.as_bytes());
    repo.write("node_modules/p/b.ts", DUP_BLOCK.as_bytes());
    repo.git(&["add", "-f", "node_modules"]);
    let with_nm = repo.commit("tracked dup under node_modules");
    assert_eq!(dup_total(&repo, &with_nm), 54);
    let out = gate(&repo, &repo.root, &with_rs, &with_nm);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("duplication: не пройдено: було 24, стало 54\n"),
        "{text}"
    );
    assert!(
        text.contains("node_modules/p/a.ts:1-15: duplication: група 1\n"),
        "{text}"
    );
}

#[test]
fn gate_rust_failures_warn_in_base_and_are_fatal_in_target() {
    let repo = Repo::new("gate-rust-fail");
    repo.write("ok.rs", rs_dup("g").as_bytes());
    // Придатний для rustc, але надто глибокий для вимірювання.
    let deep = format!("fn f() {{ {}0{}; }}\n", "(".repeat(500), ")".repeat(500));
    repo.write("deep.rs", deep.as_bytes());
    let base = repo.commit("base with nesting-limit");
    repo.write("deep.rs", b"fn d() {}\n");
    repo.write("ok2.rs", rs_dup("g").as_bytes());
    let fixed = repo.commit("fixed");
    // База: попередження, сума за відомими внесками (0), ціль росте за рахунок ok2.rs.
    let out = gate(&repo, &repo.root, &base, &fixed);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert!(stdout_of(&out).contains("duplication: не пройдено: було 0, стало 24\n"));
    let err = stderr_of(&out);
    assert_eq!(err.matches("база: deep.rs").count(), 1, "{err}");
    assert!(err.contains("nesting-limit"), "{err}");

    // Ціль: код 2, порожній stdout, один запис на файл попри відмову обох умов.
    let out = gate(&repo, &repo.root, &fixed, &base);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = stderr_of(&out);
    assert_eq!(err.matches("ревізія: deep.rs").count(), 1, "{err}");

    // Недекодований .rs, відхилений і check, і дублюванням: один запис, перша причина.
    repo.write("deep.rs", b"\xff\xfe");
    let bad = repo.commit("undecodable");
    let out = gate(&repo, &repo.root, &fixed, &bad);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = stderr_of(&out);
    assert_eq!(err.matches("ревізія: deep.rs").count(), 1, "{err}");
}

/// Відмова інструмента заступає відмову файла того самого ключа й лишається фатальною в базі.
#[cfg(unix)]
#[test]
fn gate_tool_failure_beats_rust_duplication_failure_in_base() {
    let repo = Repo::new("gate-tool-priority");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let src = format!("// CRASH\n{}", "a ".repeat(800));
    repo.write("gen.rs", src.as_bytes());
    let base = repo.commit("base");
    repo.git(&["rm", "-q", "gen.rs"]);
    let rev = repo.commit("drop");
    let script = "while read -r l; do case $l in *CRASH*) kill -SEGV $$;; esac; done";
    let out = gate_with_tools(&repo, &base, &rev, Some(script));
    assert_eq!(out.status.code(), Some(2), "{}", stderr_of(&out));
    assert!(out.stdout.is_empty());
    let err = stderr_of(&out);
    assert_eq!(err.matches("база: gen.rs").count(), 1, "{err}");
    assert!(
        err.contains("rustc") && !err.contains("nesting-limit"),
        "{err}"
    );
}

fn gate_path(repo: &Repo, dir: &Path, base: &str, arg: &str) -> Output {
    repo.run(dir, &["gate", base, "--path", arg])
}

#[test]
fn gate_path_uses_disk_bytes_git_listing_and_argument_prefix() {
    let repo = Repo::new("gate-path");
    repo.write(".gitignore", b"ignored/\ntracked-ign.test.ts\n");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    repo.write("a.test.ts", EMPTY_TS.as_bytes());
    repo.write("tracked-ign.test.ts", FULL_TS.as_bytes());
    repo.git(&["add", "-f", "tracked-ign.test.ts"]);
    let base = repo.commit("base");
    // Індекс містить інші байти, ніж диск: рахується диск.
    repo.write("ok.test.ts", EMPTY_TS.as_bytes());
    repo.git(&["add", "ok.test.ts"]);
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    repo.write("tracked-ign.test.ts", EMPTY_TS.as_bytes());
    repo.write("new.test.ts", EMPTY_TS.as_bytes());
    repo.write("ignored/x.test.ts", EMPTY_TS.as_bytes());
    repo.write("target/t.test.ts", EMPTY_TS.as_bytes());
    repo.write("target/a.ts", DUP_BLOCK.as_bytes());
    repo.write("target/b.ts", DUP_BLOCK.as_bytes());
    fs::remove_file(repo.root.join("a.test.ts")).unwrap();
    let expected = format!(
        "empty-test: не пройдено: було 1, стало 2\n\
         ./new.test.ts:2: empty-test: {MSG}\n\
         ./tracked-ign.test.ts:2: empty-test: {MSG}\n\
         duplication: не пройдено: було 0, стало 30\n\
         ./target/a.ts:1-15: duplication: група 1\n\
         ./target/b.ts:1-15: duplication: група 1\n\
         gate: не пройдено\n"
    );
    let out = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert!(out.stderr.is_empty());
    assert_eq!(stdout_of(&out), expected);
    assert_eq!(gate_path(&repo, &repo.root, &base, ".").stdout, out.stdout);
    // Завершальний роздільник аргументу не дублюється.
    let slash = gate_path(&repo, &repo.root, &base, "./");
    assert_eq!(slash.stdout, out.stdout);
    // Буквальні pathspec Git не повинні спорожнювати перелік службового `:/`.
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["gate", &base, "--path", "."])
        .current_dir(&repo.root)
        .env("GIT_LITERAL_PATHSPECS", "1");
    isolate(&mut cmd, &repo.home);
    let literal = cmd.output().unwrap();
    assert_eq!(literal.status.code(), Some(1));
    assert_eq!(literal.stdout, out.stdout);
}

#[test]
fn gate_path_and_commit_forms_agree_for_same_content() {
    let repo = Repo::new("gate-forms");
    repo.write("a.ts", DUP_BLOCK.as_bytes());
    repo.write("t.test.ts", EMPTY_TS.as_bytes());
    repo.write("c.tsx", b"export const C = () => <div>x</div>;\n");
    repo.write("r.rs", rs_dup("g").as_bytes());
    let base = repo.commit("base");
    repo.write("b.ts", DUP_BLOCK.as_bytes());
    repo.write("d.tsx", DUP_BLOCK.as_bytes());
    repo.write("s.rs", rs_dup("g").as_bytes());
    repo.write("u.test.ts", EMPTY_TS.as_bytes());
    repo.write("v.test.tsx", EMPTY_TS.as_bytes());
    let rev = repo.commit("worse");
    let commit = gate(&repo, &repo.root, &base, &rev);
    assert_eq!(commit.status.code(), Some(1));
    let commit_text = stdout_of(&commit);
    let sub = repo.root.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let alias = format!("{}/sub/..", repo.root.display());
    for (dir, arg, prefix) in [
        (&repo.root, ".", "./"),
        (&sub, "..", "../"),
        (&sub, alias.as_str(), alias.as_str()),
    ] {
        let out = gate_path(&repo, dir, &base, arg);
        assert_eq!(out.status.code(), commit.status.code(), "{arg}");
        let prefixed = if prefix == alias {
            format!("{alias}/")
        } else {
            prefix.to_string()
        };
        let expected: String = commit_text
            .lines()
            .map(|l| {
                let detail = (l.contains(".ts:") || l.contains(".tsx:") || l.contains(".rs:"))
                    && !l.starts_with("empty-test:");
                if detail && !l.starts_with("duplication:") {
                    format!("{prefixed}{l}\n")
                } else {
                    format!("{l}\n")
                }
            })
            .collect();
        assert_eq!(stdout_of(&out), expected, "{arg}");
        assert_eq!(gate_path(&repo, dir, &base, arg).stdout, out.stdout);
    }
    // `.tsx` бере участь в обох умовах: знахідка й дубль із `.ts`-партнером.
    assert!(commit_text.contains("v.test.tsx:2"), "{commit_text}");
    assert!(commit_text.contains("d.tsx:"), "{commit_text}");
    assert!(
        commit_text.contains("r.rs:1-12: duplication: група 2"),
        "{commit_text}"
    );
}

// Виявляє змішування вибірок умов, подвійний облік і розбіжність коміту та робочого дерева:
// `check` не бачить вкладених target і node_modules, дублювання бачить; регістр і не-код не рахуються.
#[test]
fn gate_reports_skipped_code_per_side_and_condition_in_both_forms() {
    let repo = Repo::new("gate-skipped");
    repo.write("a.ts", FULL_TS.as_bytes());
    repo.write("x.py", b"print(1)\n");
    let base = repo.commit("base");
    repo.write("target/y.py", b"print(2)\n");
    repo.write("node_modules/z.go", b"package z\n");
    repo.write("notes.md", b"# notes\n");
    repo.write("A.PY", b"print(3)\n");
    repo.write("copy.py", b"print(1)\n");
    let rev = repo.commit("target");
    let expected = "osavul: база: empty-test: пропущено файлів коду без підтримки: .py 1\n\
        osavul: база: duplication: пропущено файлів коду без підтримки: .py 1\n\
        osavul: ціль: empty-test: пропущено файлів коду без підтримки: .py 2\n\
        osavul: ціль: duplication: пропущено файлів коду без підтримки: .go 1, .py 3\n";
    let commit = gate(&repo, &repo.root, &base, &rev);
    let path = gate_path(&repo, &repo.root, &base, ".");
    for out in [&commit, &path] {
        assert_eq!(out.status.code(), Some(0), "{}", stderr_of(out));
        assert_eq!(stderr_of(out), expected);
    }
    assert_eq!(commit.stdout, path.stdout);
    assert_eq!(gate_path(&repo, &repo.root, &base, ".").stderr, path.stderr);
}

#[test]
fn gate_path_requires_the_top_directory_of_the_worktree_of_the_run() {
    let repo = Repo::new("gate-root");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    let sub = repo.root.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let other = Repo::new("gate-root-other");
    other.write("x.ts", b"let a = 1;\n");
    other.commit("x");
    let bare = repo.home.join("bare.git");
    repo.git(&["clone", "-q", "--bare", ".", bare.to_str().unwrap()]);
    let outside = outside_dir(&repo.home, &repo.home, "outside");

    let mut cases: Vec<(PathBuf, String)> = vec![
        (repo.root.clone(), "sub".into()),
        (sub.clone(), ".".into()),
        (repo.root.clone(), other.root.display().to_string()),
        (repo.root.clone(), "missing-dir".into()),
        (repo.root.clone(), "ok.test.ts".into()),
        (bare.clone(), ".".into()),
    ];
    for (dir, arg) in cases.drain(..) {
        let out = gate_path(&repo, &dir, &base, &arg);
        assert_eq!(out.status.code(), Some(2), "{dir:?} {arg}");
        assert!(out.stdout.is_empty(), "{dir:?} {arg}");
        assert!(!out.stderr.is_empty(), "{dir:?} {arg}");
    }
    let mut cmd = outside_command(env!("CARGO_BIN_EXE_osavul"), &outside, &repo.home);
    cmd.args(["gate", &base, "--path", "."]);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn gate_path_skips_nested_repositories_gitlinks_and_materialized_links() {
    let repo = Repo::new("gate-path-bounds");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    // Відстежувані нащадки теки, яка згодом стала вкладеним репозиторієм.
    repo.write("nested/x.test.ts", EMPTY_TS.as_bytes());
    repo.git(&["add", "nested/x.test.ts"]);
    repo.git(&["init", "-q", "nested"]);
    repo.write("nested/y.test.ts", EMPTY_TS.as_bytes());
    // Посилання в індексі, матеріалізоване звичайним файлом (core.symlinks=false).
    repo.git(&["config", "core.symlinks", "false"]);
    // Вкладений bare-репозиторій: Git перелічує його файли окремо, але це чужий репозиторій.
    repo.git(&["init", "-q", "--bare", "nested.git"]);
    repo.write("nested.git/fixture.test.ts", EMPTY_TS.as_bytes());
    repo.write("link.test.ts", EMPTY_TS.as_bytes());
    let oid = repo.git(&["hash-object", "-w", "link.test.ts"]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{oid},link.test.ts"),
    ]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,sub.test.ts",
    ]);
    repo.write("sub.test.ts", EMPTY_TS.as_bytes());
    let out = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert!(stdout_of(&out).starts_with("empty-test: пройдено: було 0, стало 0\n"));
}

#[test]
fn gate_path_keeps_ordinary_fixture_shaped_like_git_layout() {
    let repo = Repo::new("gate-path-fixture-layout");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("fx/HEAD", b"fixture\n");
    repo.write("fx/objects/o.txt", b"o\n");
    repo.write("fx/refs/r.txt", b"r\n");
    repo.write("fx/parser.test.ts", EMPTY_TS.as_bytes());
    let out = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("empty-test: не пройдено: було 0, стало 1\n"),
        "{text}"
    );
    assert!(
        text.contains(&format!("./fx/parser.test.ts:2: empty-test: {MSG}\n")),
        "{text}"
    );
}

#[cfg(unix)]
#[test]
fn gate_path_skips_symlinks_and_files_below_symlinked_directories() {
    let repo = Repo::new("gate-path-links");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    repo.write("dirlink/inner.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    fs::remove_dir_all(repo.root.join("dirlink")).unwrap();
    repo.write("real/inner.test.ts", EMPTY_TS.as_bytes());
    std::os::unix::fs::symlink("real", repo.root.join("dirlink")).unwrap();
    std::os::unix::fs::symlink("ok.test.ts", repo.root.join("alias.test.ts")).unwrap();
    // `real/inner.test.ts` — звичайний невідстежуваний файл і єдина знахідка.
    let out = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("empty-test: не пройдено: було 0, стало 1\n"),
        "{text}"
    );
    assert!(text.contains(&format!("./real/inner.test.ts:2: empty-test: {MSG}\n")));
    assert!(
        !text.contains("dirlink") && !text.contains("alias"),
        "{text}"
    );
}

#[test]
fn gate_path_target_errors_name_every_file_and_beat_violation() {
    let repo = Repo::new("gate-path-errors");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("t.test.ts", EMPTY_TS.as_bytes());
    repo.write("bad1.ts", b"function (");
    repo.write("bad2.ts", b"const = ;");
    write_newline_name(&repo);
    let out = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = stderr_of(&out);
    let odd = cfg!(unix).then_some("ревізія: \"odd");
    for name in ["ревізія: bad1.ts", "ревізія: bad2.ts"]
        .into_iter()
        .chain(odd)
    {
        assert!(err.contains(name), "{err}");
    }
}

/// Теку з невідстежуваним файлом закрито для читання: Git завершується успішно з попередженням,
/// але перелік неповний. Тест від root виконується від імені непривілейованого користувача.
#[cfg(unix)]
#[test]
fn gate_path_incomplete_untracked_listing_is_fatal_despite_git_success() {
    // Від root фікстура лежить під власним каталогом у /tmp: права змінюються лише на її шляхах.
    let repo = if is_root() {
        let shared = PathBuf::from("/tmp").join(format!("osavul-local-{}", std::process::id()));
        fs::create_dir_all(&shared).unwrap();
        set_mode(&shared, 0o755);
        Repo::new_in(shared.join("gate-path-locked"))
    } else {
        Repo::new("gate-path-locked")
    };
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    repo.write("archived.ts", b"let a = 1;\n");
    let base = repo.commit("base");
    // Відома помилка файла бази має пережити фатальну відмову переліку диска.
    let oid = repo.git(&["rev-parse", "HEAD:archived.ts"]);
    let obj = repo.loose_object(&oid);
    make_writable(&obj);
    fs::write(&obj, b"not a zlib stream").unwrap();
    repo.write("archived.ts", b"let b = 2;\n");
    repo.write("locked/h.test.ts", EMPTY_TS.as_bytes());
    let fixture = repo.root.parent().unwrap().to_path_buf();
    let dirs = vec![fixture, repo.root.clone()];
    let run = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        cmd.args(["gate", &base, "--path", "."])
            .current_dir(&repo.root);
        isolate(&mut cmd, &repo.home);
        if is_root() {
            // Інакше Git відмовить через власника репозиторію, а не через теку.
            fs::write(
                repo.home.join("empty-gitconfig"),
                b"[safe]\n\tdirectory = *\n",
            )
            .unwrap();
            for d in &dirs {
                set_mode(d, 0o755);
            }
            set_mode(&repo.home, 0o755);
            std::os::unix::process::CommandExt::uid(&mut cmd, 65534);
            std::os::unix::process::CommandExt::gid(&mut cmd, 65534);
        }
        cmd.output().unwrap()
    };
    let control = run();
    assert_eq!(control.status.code(), Some(1), "{}", stderr_of(&control));

    struct Restore(PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            set_mode(&self.0, 0o755);
        }
    }
    let _guard = Restore(repo.root.join("locked"));
    set_mode(&repo.root.join("locked"), 0o000);
    let out = run();
    assert_eq!(out.status.code(), Some(2), "{}", stderr_of(&out));
    assert!(out.stdout.is_empty());
    assert!(
        stderr_of(&out).contains("невідстежуваних"),
        "{}",
        stderr_of(&out)
    );
    assert!(
        stderr_of(&out).contains("archived.ts"),
        "{}",
        stderr_of(&out)
    );
}

/// Відносні GIT_DIR і GIT_WORK_TREE діють від теки запуску: перелік не має «переїжджати» в корінь.
#[cfg(unix)]
#[test]
fn gate_path_keeps_relative_git_context_from_subdirectory() {
    let repo = Repo::new("gate-path-relative-ctx");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("sub/keep.txt", b"x\n");
    repo.write("ignored.test.ts", EMPTY_TS.as_bytes());
    repo.write(".gitignore", b"ignored.test.ts\n");
    repo.git(&["add", "-f", "ignored.test.ts"]);
    let sub = repo.root.join("sub");
    let run = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        cmd.args(args)
            .current_dir(&sub)
            .env("GIT_DIR", "../.git")
            .env("GIT_WORK_TREE", "..");
        isolate(&mut cmd, &repo.home);
        cmd.output().unwrap()
    };
    let out = run(&["gate", &base, "--path", ".."]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert!(
        stdout_of(&out).contains(&format!("../ignored.test.ts:2: empty-test: {MSG}\n")),
        "{}",
        stdout_of(&out)
    );
}

/// Звичайний файл на місці відстежуваного посилання (core.symlinks=true) аналізується за диском.
#[cfg(unix)]
#[test]
fn gate_path_analyzes_regular_file_replacing_tracked_symlink() {
    let repo = Repo::new("gate-path-link-replaced");
    repo.git(&["config", "core.symlinks", "true"]);
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    std::os::unix::fs::symlink("ok.test.ts", repo.root.join("a.test.ts")).unwrap();
    let base = repo.commit("base");
    fs::remove_file(repo.root.join("a.test.ts")).unwrap();
    repo.write("a.test.ts", EMPTY_TS.as_bytes());
    let out = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert!(
        stdout_of(&out).contains(&format!("./a.test.ts:2: empty-test: {MSG}\n")),
        "{}",
        stdout_of(&out)
    );
}

/// Налаштований у репозиторії `core.fsmonitor` — це виконуваний скрипт; gate не має його запускати.
#[cfg(unix)]
#[test]
fn gate_path_does_not_run_fsmonitor_hook() {
    let repo = Repo::new("gate-path-fsmonitor");
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    let marker = repo.home.join("fsmonitor-ran");
    let hook = repo.home.join("fsmonitor.sh");
    fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
    set_mode(&hook, 0o755);
    repo.git(&["config", "core.fsmonitor", hook.to_str().unwrap()]);
    // Контроль: сам Git скрипт запускає.
    repo.git(&["status", "--short"]);
    assert!(marker.exists(), "контрольний запуск Git не виконав скрипта");
    fs::remove_file(&marker).unwrap();
    let out = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert!(!marker.exists(), "gate виконав скрипт core.fsmonitor");
}

#[cfg(target_os = "linux")]
#[test]
fn gate_path_accepts_non_utf8_worktree_root_argument() {
    use std::os::unix::ffi::OsStrExt;
    let base_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("cx-{}-gate-raw-root", std::process::id()));
    let _ = fs::remove_dir_all(&base_dir);
    let name = std::ffi::OsStr::from_bytes(b"repo\xff");
    let root = base_dir.join(name);
    let home = base_dir.join("home");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&home).unwrap();
    let repo = Repo { root, home };
    repo.git(&["init", "-q", "-b", "main"]);
    repo.write("ok.test.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    repo.write("t.test.ts", EMPTY_TS.as_bytes());

    let dot = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(dot.status.code(), Some(1), "{}", stderr_of(&dot));
    let line = format!("t.test.ts:2: empty-test: {MSG}\n");
    assert!(
        dot.stdout
            .windows(line.len() + 2)
            .any(|w| w == format!("./{line}").as_bytes())
    );

    let mut arg = b"../".to_vec();
    arg.extend_from_slice(b"repo\xff");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["gate", &base, "--path"])
        .arg(std::ffi::OsStr::from_bytes(&arg))
        .current_dir(&repo.root);
    isolate(&mut cmd, &repo.home);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let mut expected = arg.clone();
    expected.push(b'/');
    expected.extend_from_slice(line.as_bytes());
    assert!(
        out.stdout
            .windows(expected.len())
            .any(|w| w == expected.as_slice())
    );
}

/// Рахунки валідного JS-сімейства: (шлях, вміст, cyclomatic, cognitive, loc) — виведені вручну.
const JS_FAMILY: [(&str, &str, u64, u64, u64); 7] = [
    (
        "c.cjs",
        "const a = require(\"a\");\nmodule.exports = function (x) { return x || a; };\n",
        2,
        1,
        2,
    ),
    (
        "d.d.cts",
        "declare function d(): void;\nexport = d;\n",
        0,
        0,
        2,
    ),
    ("e.d.mts", "export declare function e(): void;\n", 0, 0, 1),
    (
        "k.cts",
        "import a = require(\"a\");\nexport = function (x: number) { return x > 1 ? a : 2; };\n",
        2,
        1,
        2,
    ),
    (
        "m.mjs",
        "import a from \"a\";\nexport function g(x) { while (x) { x--; } return a; }\n",
        2,
        1,
        2,
    ),
    (
        "m.mts",
        "export function h(x: number): number { if (x) { return 1; } else { return 2; } }\n",
        2,
        2,
        1,
    ),
    (
        "x.js",
        "function f(x) { if (x) { return 1; } else { return 2; } }\n",
        2,
        2,
        1,
    ),
];

#[test]
fn js_family_scores_match_by_hand_for_commit_and_local_input() {
    let repo = Repo::new("js-family-scores");
    let dir = local_dir("js-family-scores");
    for (path, src, ..) in JS_FAMILY {
        repo.write(path, src.as_bytes());
        fs::write(dir.join(path), src).unwrap();
    }
    repo.commit("js");
    for (n, metric) in ["cyclomatic", "cognitive", "loc"].into_iter().enumerate() {
        let pick = |t: &(&str, &str, u64, u64, u64)| [t.2, t.3, t.4][n];
        let want: Vec<(&str, u64)> = JS_FAMILY.iter().map(|t| (t.0, pick(t))).collect();
        let total: u64 = want.iter().map(|w| w.1).sum();
        let commit = repo.run(&repo.root, &["complexity", "HEAD", "--metric", metric]);
        let local = local_run(
            &dir,
            &["complexity", "--path", ".", "--metric", metric],
            false,
        );
        for out in [&commit, &local] {
            assert_eq!(out.status.code(), Some(0), "{metric}");
            let v = json_of(out);
            assert_eq!(files_of(&v, metric), scored(&want), "{metric}");
            assert_eq!(v["total"], total, "{metric}");
            assert_eq!(v["complete"], true);
            assert_eq!(v["methodologies"][1]["id"], format!("js-{metric}").as_str());
        }
        let again = repo.run(&repo.root, &["complexity", "HEAD", "--metric", metric]);
        assert_eq!(commit.stdout, again.stdout);
    }
}

#[test]
fn typescript_annotations_in_javascript_are_a_partial_failure() {
    let repo = Repo::new("js-annotated");
    repo.write("ok.ts", IF_ELSE.as_bytes());
    repo.write("bad.js", IF_ELSE.as_bytes());
    repo.write("bad.jsx", IF_ELSE.as_bytes());
    repo.commit("mixed");
    let dir = local_dir("js-annotated");
    for f in ["ok.ts", "bad.js", "bad.jsx"] {
        fs::write(dir.join(f), IF_ELSE).unwrap();
    }
    let commit = repo.run(&repo.root, &["complexity", "HEAD"]);
    let local = local_run(&dir, &["complexity", "--path", "."], false);
    for out in [commit, local] {
        assert_eq!(out.status.code(), Some(1));
        let v = json_of(&out);
        assert_eq!(v["complete"], false);
        assert_eq!(v["total"], serde_json::Value::Null);
        let files = v["files"].as_array().unwrap();
        assert_eq!(files.len(), 3);
        let paths: Vec<_> = files.iter().map(|f| f["path"].as_str().unwrap()).collect();
        assert_eq!(paths, ["bad.js", "bad.jsx", "ok.ts"]);
        for bad in &files[..2] {
            assert_eq!(bad["error"], "syntax-error");
            assert_eq!(bad["cyclomatic"], serde_json::Value::Null);
        }
        assert_eq!(files[2]["cyclomatic"], 2);
    }
}

const TSX_VIEW: &str = "function View() {\n  const props = a || {};\n  return (\n    <>\n      <Box {...props}>\n        Перший\n\n        Другий\n        {/* примітка\n            продовження */}\n        {cond && <X/>}\n        {items.map(x => x.ok ? <A/> : <B/>)}\n      </Box>\n    </>\n  );\n}\n";

#[test]
fn tsx_is_selected_by_all_complexity_selectors_and_coverage() {
    let dir = local_dir("tsx-all");
    fs::write(dir.join("v.tsx"), TSX_VIEW).unwrap();
    fs::write(dir.join("w.TSX"), TSX_VIEW).unwrap();
    fs::write(dir.join("w.jsx"), TSX_VIEW).unwrap();
    for (sel, want) in [("cyclomatic", 5), ("cognitive", 4), ("loc", 13)] {
        for target in [".", "v.tsx"] {
            let out = local_run(
                &dir,
                &["complexity", "--path", target, "--metric", sel],
                false,
            );
            assert_eq!(out.status.code(), Some(0), "{sel} {target}");
            let v = json_of(&out);
            assert_eq!(v["methodologies"][0]["version"], 2);
            assert_eq!(
                v["scope"]["suffixes"],
                serde_json::json!([
                    ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".rs"
                ])
            );
            assert!(v["scope"].get("suffix").is_none());
            // Вибірка `.` містить і `v.tsx`, і `w.jsx`; `w.TSX` лишається поза переліком.
            let files = if target == "." { 2 } else { 1 };
            assert_eq!(v["total"], want * files, "{sel} {target}");
            assert_eq!(v["files"].as_array().unwrap().len(), files as usize);
        }
    }
    let cov = |lcov: &str| {
        fs::write(dir.join("r.info"), lcov).unwrap();
        local_run(
            &dir,
            &["coverage", "--path", ".", "--lcov", "r.info"],
            false,
        )
    };
    let out = cov("SF:v.tsx\nDA:2,1\nDA:3,0\nend_of_record\n");
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(v["methodologies"][0]["version"], 2);
    assert_eq!(
        v["methodologies"][1],
        serde_json::json!({"id": "js-coverage", "version": 1})
    );
    // `w.jsx` без `SF` дає 2 непокриті виконувані рядки: 1 з 4 покрито.
    assert_eq!(v["files"].as_array().unwrap().len(), 2);
    assert_eq!(v["files"][1]["path"], "w.jsx");
    assert_eq!(v["files"][1]["inReport"], false);
    assert_eq!(v["files"][1]["linesToCover"], 2);
    assert_eq!(v["total"]["lineCoverage"], 25.0);
    let out = cov("SF:nope.tsx\nDA:1,1\nend_of_record\n");
    assert_eq!(out.status.code(), Some(1));
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    assert_eq!(v["unresolved"][0]["path"], "nope.tsx");
    let out = cov("SF:v.TSX\nDA:1,1\nend_of_record\n");
    assert_eq!(json_of(&out)["unresolved"].as_array().unwrap().len(), 0);
}

fn rust_meta(metric: &str, input: &str) -> String {
    rust_meta_skipping(metric, input, "")
}

/// `unsupported` — вміст об'єкта `scope.skipped.unsupported`, напр. `".mjs":1`.
fn rust_meta_skipping(metric: &str, input: &str, unsupported: &str) -> String {
    format!(
        "\"methodologies\":[{{\"id\":\"ts-{metric}\",\"version\":2}},{{\"id\":\"js-{metric}\",\"version\":1}},{{\"id\":\"rust-{metric}\",\"version\":1}}],\"scope\":{{\"input\":\"{input}\",\"entries\":\"regular-files\",\"suffixes\":[\".ts\",\".tsx\",\".mts\",\".cts\",\".js\",\".jsx\",\".mjs\",\".cjs\",\".rs\"],\"skipped\":{{\"unsupported\":{{{unsupported}}},\"generated\":{{}}}}}}"
    )
}

fn files_of(v: &serde_json::Value, key: &str) -> Vec<(String, serde_json::Value)> {
    v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["path"].as_str().unwrap().to_string(), f[key].clone()))
        .collect()
}

fn scored(items: &[(&str, u64)]) -> Vec<(String, serde_json::Value)> {
    items
        .iter()
        .map(|(p, n)| (p.to_string(), serde_json::json!(n)))
        .collect()
}

// Виявляє неправильний відбір `.rs` у коміті (виконуваний, під target, посилання, gitlink, `.RS`)
// і вплив пізнішої зміни робочої копії на результат старої ревізії.
#[test]
fn commit_loc_mixes_languages_and_ignores_later_changes() {
    let repo = Repo::new("loc-mixed");
    repo.write("a.ts", b"function a() {}\nlet b;\n");
    repo.write("b.tsx", b"const c = 1;\n");
    repo.write("c.rs", b"// c\nfn f() {\n}\n");
    repo.write("run.rs", b"fn main() {}\n");
    repo.write("target/t.rs", b"fn t() {}\nfn u() {}\n");
    repo.write("X.RS", b"fn x() {}\n");
    repo.write("x.py", b"a = 1\n");
    repo.git(&["add", "-A"]);
    let target = repo.home.join("link-target");
    fs::write(&target, b"c.rs").unwrap();
    let link_blob = repo.git(&["hash-object", "-w", target.to_str().unwrap()]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{link_blob},link.rs"),
    ]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,sub.rs",
    ]);
    repo.git(&["update-index", "--chmod=+x", "run.rs"]);
    repo.git(&["commit", "-q", "-m", "one"]);
    let old = repo.git(&["rev-parse", "HEAD"]);

    let cases: [(&str, [u64; 5], u64); 2] = [
        ("loc", [2, 1, 2, 1, 2], 8),
        ("cyclomatic", [1, 0, 1, 1, 2], 5),
    ];
    let paths = ["a.ts", "b.tsx", "c.rs", "run.rs", "target/t.rs"];
    let mut firsts = Vec::new();
    for (metric, scores, total) in cases {
        let args = ["complexity", old.as_str(), "--metric", metric];
        let first = repo.run(&repo.root, &args);
        assert_eq!(first.status.code(), Some(0), "{metric}");
        let text = String::from_utf8(first.stdout.clone()).unwrap();
        assert!(
            text.starts_with(&format!(
                "{{\"sha\":\"{old}\",\"source\":\"osavul\",{},\"complete\":true,\"files\":[",
                rust_meta_skipping(metric, "git-tree", "\".py\":1")
            )),
            "{metric}"
        );
        assert!(
            text.ends_with(&format!("],\"total\":{total}}}\n")),
            "{text}"
        );
        let want: Vec<(&str, u64)> = paths.iter().copied().zip(scores).collect();
        assert_eq!(
            files_of(&json_of(&first), metric),
            scored(&want),
            "{metric}"
        );
        firsts.push((args, first));
    }
    let default = repo.run(&repo.root, &["complexity", old.as_str()]);
    assert_eq!(default.stdout, firsts[1].1.stdout);

    repo.write("c.rs", b"fn changed() {}\n");
    repo.write("new.rs", b"fn n() {}\n");
    repo.commit("two");
    for (args, first) in &firsts {
        assert_eq!(repo.run(&repo.root, args).stdout, first.stdout);
    }
    assert_eq!(
        repo.run(&repo.root, &["complexity", old.as_str()]).stdout,
        default.stdout
    );
}

// Виявляє, що локальний відбір `.rs` не дотримується правила вкладеного `target`, явного кореня й
// посилань; запуск із порожнім PATH доводить, що `rustc` не потрібен.
#[test]
fn local_loc_selection_matrix_without_rustc() {
    let dir = local_dir("loc-select");
    let w = |p: &str, c: &str| {
        let full = dir.join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    };
    w("a.ts", "function a() {}\n");
    w("c.rs", "fn c() {}\nfn d() {}\n");
    w("target/a.tsx", "const a = 1;\n");
    w("target/b.rs", "fn b() {}\n");
    w("target/deep/c.rs", "fn b() {}\n");
    w("target/target/d.rs", "fn d() {}\n");
    w("src/target/x.rs", "fn x() {}\n");
    w("mytarget/y.rs", "fn y() {}\n");
    w("X.RS", "fn x() {}\n");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("c.rs", dir.join("link.rs")).unwrap();
        std::os::unix::fs::symlink("target", dir.join("tlink")).unwrap();
    }
    let run = |args: &[&str]| local_run(&dir, args, false);

    // Метрика, бали каталогу, сума, бали явного кореня `target`, файл `target/b.rs`, посилання.
    type Case = (&'static str, [u64; 4], u64, [u64; 3], u64, u64);
    let cases: [Case; 2] = [
        ("loc", [1, 2, 1, 1], 5, [1, 1, 1], 1, 2),
        ("cyclomatic", [1, 2, 1, 0], 4, [0, 1, 1], 1, 2),
    ];
    for (metric, dir_scores, total, root_scores, file, link) in cases {
        let out = run(&["complexity", "--path", ".", "--metric", metric]);
        assert_eq!(out.status.code(), Some(0), "{metric}");
        let v = json_of(&out);
        let names = ["a.ts", "c.rs", "mytarget/y.rs", "target/a.tsx"];
        let want: Vec<(&str, u64)> = names.into_iter().zip(dir_scores).collect();
        assert_eq!(files_of(&v, metric), scored(&want), "{metric}");
        assert_eq!(v["total"], total, "{metric}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains(&rust_meta(metric, "directory")), "{metric}");

        // Явний корінь `target`: обидва файли, але його власні вкладені `target` пропускаються.
        let out = run(&["complexity", "--path", "target", "--metric", metric]);
        assert_eq!(out.status.code(), Some(0), "{metric}");
        let names = ["a.tsx", "b.rs", "deep/c.rs"];
        let want: Vec<(&str, u64)> = names.into_iter().zip(root_scores).collect();
        assert_eq!(files_of(&json_of(&out), metric), scored(&want), "{metric}");

        let out = run(&["complexity", "--path", "target/b.rs", "--metric", metric]);
        assert_eq!(out.status.code(), Some(0), "{metric}");
        let v = json_of(&out);
        assert_eq!(v["scope"]["input"], "file");
        assert_eq!(files_of(&v, metric), scored(&[("b.rs", file)]), "{metric}");
        #[cfg(unix)]
        {
            let out = run(&["complexity", "--path", "link.rs", "--metric", metric]);
            assert_eq!(out.status.code(), Some(0), "{metric}");
            assert_eq!(
                files_of(&json_of(&out), metric),
                scored(&[("link.rs", link)]),
                "{metric}"
            );
        }
        #[cfg(not(unix))]
        let _ = link;
    }
    // Явне посилання вимірюється за суфіксом переданого імені: `.ts` із цілі `.rs` не стає Rust.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("c.rs", dir.join("as-ts.ts")).unwrap();
        std::os::unix::fs::symlink("a.ts", dir.join("as-rs.rs")).unwrap();
        let out = run(&["complexity", "--path", "as-ts.ts"]);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(json_of(&out)["files"][0]["error"], "syntax-error");
        let out = run(&["complexity", "--path", "as-rs.rs"]);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(json_of(&out)["files"][0]["error"], "syntax-error");
    }
    let implicit = run(&["complexity", "--path", "."]);
    let explicit = run(&["complexity", "--path", ".", "--metric", "cyclomatic"]);
    assert_eq!(implicit.stdout, explicit.stdout);
}

const COG_RS: &str = "fn f(a: bool, b: bool) {\n    if a {\n        if a && b || a {}\n    }\n}\n";
const COG_TS: &str = "function f(a, b) { if (a) { if (a && b) {} } }\n";

#[test]
fn commit_cognitive_mixes_languages_and_ignores_later_changes() {
    let repo = Repo::new("cog-mixed");
    repo.write("a.ts", COG_TS.as_bytes());
    repo.write("c.rs", COG_RS.as_bytes());
    repo.write("target/t.rs", b"fn t(a: bool) { if a {} }\n");
    repo.write("X.RS", COG_RS.as_bytes());
    repo.commit("one");
    let old = repo.git(&["rev-parse", "HEAD"]);
    let args = ["complexity", old.as_str(), "--metric", "cognitive"];
    let first = repo.run(&repo.root, &args);
    assert_eq!(first.status.code(), Some(0));
    let text = String::from_utf8(first.stdout.clone()).unwrap();
    assert!(text.starts_with(&format!(
        "{{\"sha\":\"{old}\",\"source\":\"osavul\",{},\"complete\":true,\"files\":[",
        rust_meta("cognitive", "git-tree")
    )));
    // Rust: if 1 + вкладений if 2 + послідовність && || (2) = 5; TypeScript: 1 + 2 + 1 = 4.
    let want = scored(&[("a.ts", 4), ("c.rs", 5), ("target/t.rs", 1)]);
    assert_eq!(files_of(&json_of(&first), "cognitive"), want);
    assert!(text.ends_with("],\"total\":10}\n"), "{text}");

    repo.write("c.rs", b"fn changed() {}\n");
    repo.commit("two");
    assert_eq!(repo.run(&repo.root, &args).stdout, first.stdout);
}

#[test]
fn local_cognitive_selection_without_rustc() {
    let dir = local_dir("cog-select");
    let w = |p: &str, c: &str| {
        let full = dir.join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    };
    w("a.ts", COG_TS);
    w("c.rs", COG_RS);
    w("target/a.tsx", COG_TS);
    w("target/b.rs", COG_RS);
    w("target/deep/c.rs", COG_RS);
    w("mytarget/y.rs", "fn y(a: bool) { if a {} }\n");
    let run = |args: &[&str]| local_run(&dir, args, false);
    let metric = "cognitive";
    let out = run(&["complexity", "--path", ".", "--metric", metric]);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    let want = scored(&[
        ("a.ts", 4),
        ("c.rs", 5),
        ("mytarget/y.rs", 1),
        ("target/a.tsx", 4),
    ]);
    assert_eq!(files_of(&v, metric), want);
    assert_eq!(v["total"], 14);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains(&rust_meta(metric, "directory")));

    let out = run(&["complexity", "--path", "target", "--metric", metric]);
    let want = scored(&[("a.tsx", 4), ("b.rs", 5), ("deep/c.rs", 5)]);
    assert_eq!(files_of(&json_of(&out), metric), want);
    let out = run(&["complexity", "--path", "target/b.rs", "--metric", metric]);
    let v = json_of(&out);
    assert_eq!(v["scope"]["input"], "file");
    assert_eq!(files_of(&v, metric), scored(&[("b.rs", 5)]));
}

#[test]
fn rust_metadata_is_independent_of_inventory() {
    let repo = Repo::new("loc-meta");
    repo.write("README.md", b"x\n");
    repo.commit("empty");
    for metric in ["loc", "cyclomatic", "cognitive"] {
        let out = repo.run(&repo.root, &["complexity", "HEAD", "--metric", metric]);
        assert_eq!(out.status.code(), Some(0));
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains(&rust_meta(metric, "git-tree")));
        assert!(text.ends_with("\"complete\":true,\"files\":[],\"total\":0}\n"));
    }

    for (n, metric) in ["loc", "cyclomatic", "cognitive"].into_iter().enumerate() {
        let one = u64::from(metric != "cognitive");
        let dir = local_dir(&format!("loc-meta{n}"));
        let run = |args: &[&str]| local_run(&dir, args, false);
        let args = ["complexity", "--path", ".", "--metric", metric];
        let meta_of = |out: &Output| {
            let v = json_of(out);
            (
                v["methodologies"].clone(),
                v["scope"]["suffixes"].clone(),
                v["complete"].clone(),
                v["total"].clone(),
            )
        };
        let full = (
            serde_json::json!([
                {"id": format!("ts-{metric}"), "version": 2},
                {"id": format!("js-{metric}"), "version": 1},
                {"id": format!("rust-{metric}"), "version": 1}
            ]),
            serde_json::json!([
                ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".rs"
            ]),
        );
        let out = run(&args);
        assert_eq!(out.status.code(), Some(0));
        let (m, s, c, t) = meta_of(&out);
        assert_eq!(
            (m, s, c, t),
            (full.0.clone(), full.1.clone(), true.into(), 0.into())
        );

        fs::write(dir.join("a.ts"), "function a() {}\n").unwrap();
        let out = run(&args);
        assert_eq!(meta_of(&out).0, full.0);
        assert_eq!(meta_of(&out).1, full.1);
        fs::remove_file(dir.join("a.ts")).unwrap();
        fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap();
        let out = run(&args);
        assert_eq!(meta_of(&out).0, full.0);
        assert_eq!(meta_of(&out).1, full.1);

        fs::write(dir.join("a.ts"), "function a() {}\n").unwrap();
        fs::write(dir.join("bad.rs"), "fn async() {}\n").unwrap();
        fs::write(dir.join("bad2.rs"), b"fn f() {}\n\xff").unwrap();
        let out = run(&args);
        assert_eq!(out.status.code(), Some(1));
        let v = json_of(&out);
        assert_eq!(v["methodologies"], full.0);
        assert_eq!(v["scope"]["suffixes"], full.1);
        assert_eq!(v["complete"], false);
        assert!(v["total"].is_null());
        let files = v["files"].as_array().unwrap();
        let by = |p: &str| files.iter().find(|f| f["path"] == p).unwrap();
        assert_eq!(by("a.rs")[metric], one);
        assert_eq!(by("a.ts")[metric], one);
        assert!(by("bad.rs")[metric].is_null());
        assert_eq!(by("bad.rs")["error"], "syntax-error");
        assert!(by("bad2.rs")[metric].is_null());
        assert_eq!(by("bad2.rs")["error"], "invalid-utf8");
    }
}

#[test]
fn rust_loc_examples_score_independently_in_one_run() {
    let dir = local_dir("loc-rust");
    let cases: [(&str, &str, u64); 14] = [
        (
            "a_lit.rs",
            "fn f() {\n    let s = \"a\n\n// not\n/* x */\";\n}\n",
            6,
        ),
        (
            "b_lit_noblank.rs",
            "fn f() {\n    let s = \"a\n// not\n/* x */\";\n}\n",
            5,
        ),
        ("c_raw.rs", "const R: &str = r#\"\n//\n\n/*\n\"#;\n", 5),
        ("d_doc.rs", "/// doc\nfn f() {}\n", 1),
        ("e_attr.rs", "#[doc = \"x\"]\nfn f() {}\n", 2),
        ("f_lf.rs", "fn a() {\n    1;\n}\n", 3),
        ("g_crlf.rs", "fn a() {\r\n    1;\r\n}\r\n", 3),
        (
            "h_uni.rs",
            "const S: &str = \"ёё\"; fn g() {}\nfn h() {}",
            2,
        ),
        ("i_group.rs", "fn f()\n{\n}\n", 3),
        (
            "j_macro.rs",
            "macro_rules! m {\n    ($x:expr) => { $x };\n}\nfn f() { m!(\n    1\n); }\n",
            6,
        ),
        (
            "k_cfg.rs",
            "#[cfg(any())]\nfn off() {}\n#[cfg(test)]\nmod t {\n    fn x() {}\n}\n",
            6,
        ),
        ("l_gen.rs", "fn gen() {}\n", 1),
        ("m_become.rs", "fn f() { become g(); }\n", 1),
        (
            "n_shebang.rs",
            "#!/usr/bin/env x\n#![allow(dead_code)]\nfn f() {}\n",
            2,
        ),
    ];
    let mut total = 0;
    for (name, src, want) in &cases {
        fs::write(dir.join(name), src).unwrap();
        total += want;
    }
    let out = local_run(
        &dir,
        &["complexity", "--path", ".", "--metric", "loc"],
        false,
    );
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    let want: Vec<(String, serde_json::Value)> = cases
        .iter()
        .map(|(n, _, w)| (n.to_string(), serde_json::json!(w)))
        .collect();
    assert_eq!(files_of(&v, "loc"), want);
    assert_eq!(v["total"], total);
}

// Виявляє прийняття входів, які погоджено відхиляти (E1–E6), і часткове зарахування бала.
#[test]
fn rejected_rust_inputs_give_syntax_error_without_score() {
    let dir = local_dir("loc-e");
    let inputs = [
        "fn f() { let _ = gen { yield 1; }; }",
        "fn f() { do yeet 1; }",
        "final fn f() {}",
        "fn async() {}",
        "fn try() {}",
        "trait T { fn f(u8); }",
        "fn ok() {}\nfn late() { let x = (1 +); }\n",
    ];
    for (i, src) in inputs.iter().enumerate() {
        fs::write(dir.join(format!("e{i}.rs")), src).unwrap();
    }
    fs::write(dir.join("ok.rs"), "fn ok() {}\n").unwrap();
    for metric in ["loc", "cyclomatic", "cognitive"] {
        let out = local_run(
            &dir,
            &["complexity", "--path", ".", "--metric", metric],
            false,
        );
        assert_eq!(out.status.code(), Some(1), "{metric}");
        let v = json_of(&out);
        for f in v["files"].as_array().unwrap() {
            if f["path"] == "ok.rs" {
                assert_eq!(f[metric], u64::from(metric != "cognitive"));
            } else {
                assert!(f[metric].is_null(), "{f}");
                assert_eq!(f["error"], "syntax-error", "{f}");
            }
        }
    }
}

/// Файли Rust задаються повною обгорткою; усі форми мають оцінку допуску 4·n+6, 2·n+8, n+8, 5·n+10.
fn deep_forms(n: usize) -> [(&'static str, String); 4] {
    [
        (
            "if",
            format!("fn f(){{ {}{} }}\n", "if a { ".repeat(n), "}".repeat(n)),
        ),
        (
            "paren",
            format!("fn f(){{ {}0{}; }}\n", "(".repeat(n), ")".repeat(n)),
        ),
        ("not", format!("fn f(){{ {}x; }}\n", "!".repeat(n))),
        (
            "elseif",
            format!("fn f(){{ if a {{}}{} }}\n", " else if a {}".repeat(n)),
        ),
    ]
}

// Виявляє аварійне завершення процесу на глибоких входах і втрату сусіднього файла після відмови.
#[test]
fn deep_rust_files_get_scores_or_nesting_limit_and_neighbours_survive() {
    let dir = local_dir("loc-deep");
    for metric in ["loc", "cyclomatic", "cognitive"] {
        let sizes = [
            ("if", 200),
            ("paren", 500),
            ("not", 1000),
            ("elseif", 50_000),
        ];
        for (i, (form, src)) in deep_forms(100).into_iter().enumerate() {
            fs::write(dir.join(format!("a{i}-ok-{form}.rs")), src).unwrap();
        }
        for (i, (form, size)) in sizes.into_iter().enumerate() {
            let src = deep_forms(size)
                .into_iter()
                .find(|(f, _)| *f == form)
                .unwrap()
                .1;
            fs::write(dir.join(format!("b{i}-big-{form}.rs")), src).unwrap();
        }
        // Допустима глибока частина, за якою йде помилка розбору.
        let late = format!("{}fn g() {{ let x = (1 +); }}\n", deep_forms(100)[0].1);
        fs::write(dir.join("c-late.rs"), late).unwrap();
        // Надмірний файл із помилкою граматики теж дістає `nesting-limit`.
        fs::write(dir.join("d-wide-broken.rs"), "a ".repeat(800)).unwrap();
        fs::write(dir.join("z-next.rs"), "fn z() {}\n").unwrap();
        let args = ["complexity", "--path", ".", "--metric", metric];
        let out = local_run(&dir, &args, false);
        assert_eq!(out.status.code(), Some(1), "{metric}");
        let v = json_of(&out);
        let scores: Vec<(String, serde_json::Value, serde_json::Value)> = v["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f["path"].as_str().unwrap().to_string(),
                    f[metric].clone(),
                    f["error"].clone(),
                )
            })
            .collect();
        for (path, score, error) in &scores {
            if path.contains("-big-") || path.starts_with('d') {
                assert!(score.is_null() && error == "nesting-limit", "{path}");
            } else if path.starts_with('c') {
                assert!(score.is_null() && error == "syntax-error", "{path}");
            } else {
                assert!(score.is_u64() && error.is_null(), "{path}: {score}");
            }
        }
        assert_eq!(scores.last().unwrap().1, u64::from(metric != "cognitive"));
        assert_eq!(v["total"], serde_json::Value::Null);
        assert_eq!(out.stdout, local_run(&dir, &args, false).stdout);
    }
}

#[test]
fn explicit_rust_file_is_measured_by_duplication_and_rejected_by_coverage() {
    let dir = local_dir("loc-explicit");
    fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(dir.join("r.info"), "SF:a.rs\nDA:1,1\nend_of_record\n").unwrap();
    let out = local_run(&dir, &["duplication", "--path", "a.rs"], false);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(v["scope"]["input"], "file");
    assert_eq!(v["files"][0]["path"], "a.rs");
    assert_eq!(v["files"][0]["lines"], 2);
    let args = ["coverage", "--path", "a.rs", "--lcov", "r.info"];
    let out = local_run(&dir, &args, false);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
    for metric in ["loc", "cyclomatic", "cognitive"] {
        let out = local_run(
            &dir,
            &["complexity", "--path", "a.rs", "--metric", metric],
            false,
        );
        assert_eq!(out.status.code(), Some(0), "{metric}");
        assert_eq!(
            json_of(&out)["files"][0][metric],
            u64::from(metric != "cognitive")
        );
    }
    let out = local_run(&dir, &["complexity", "--path", "a.rs"], false);
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn coverage_local_mixed_languages_without_cargo() {
    let dir = local_dir("cov-mixed");
    fs::create_dir_all(dir.join("pkg/target")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(dir.join("a.ts"), ONE_IF).unwrap();
    fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(dir.join("pkg/target/a.rs"), "fn skipped() {}\n").unwrap();
    fs::write(dir.join("pkg/target/a.ts"), ONE_IF).unwrap();
    fs::write(dir.join("tests/t.rs"), "fn t() {}\n").unwrap();
    fs::write(dir.join("tests/t.ts"), ONE_IF).unwrap();
    fs::write(
        dir.join("r.info"),
        "SF:a.rs\nDA:1,1\nend_of_record\nSF:a.ts\nDA:1,1\nend_of_record\n\
         SF:pkg/target/a.rs\nDA:99,1\nend_of_record\nSF:tests/t.rs\nDA:99,1\nend_of_record\n\
         SF:tests/t.ts\nDA:99,1\nend_of_record\n",
    )
    .unwrap();
    let args = [
        "coverage", "--path", ".", "--lcov", "r.info", "--tests", "tests",
    ];
    let out = local_run(&dir, &args, false);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json_of(&out);
    assert_eq!(
        v["methodologies"],
        serde_json::json!([
            {"id": "ts-coverage", "version": 2},
            {"id": "js-coverage", "version": 1},
            {"id": "rust-coverage", "version": 1}
        ])
    );
    assert_eq!(
        v["scope"]["suffixes"],
        serde_json::json!([
            ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".rs"
        ])
    );
    assert!(v.get("methodology").is_none());
    let names: Vec<_> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["a.rs", "a.ts", "pkg/target/a.ts"]);
    assert_eq!(v["files"][0]["inReport"], true);
    assert_eq!(v["files"][0]["linesToCover"], 1);
    assert_eq!(v["files"][2]["inReport"], false);

    // Безпосередній `a.rs` у вибраному корені з назвою `target` відбирається.
    fs::write(dir.join("pkg/target/r.info"), "").unwrap();
    let root = dir.join("pkg/target");
    let out = local_run(
        &root,
        &["coverage", "--path", ".", "--lcov", "r.info"],
        false,
    );
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    let names: Vec<_> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["a.rs", "a.ts"]);
}

/// Блок виключеного файла не дає виміру, `unresolved` і пропуску; невідомий `.js` — `unresolved`.
#[test]
fn coverage_ignores_excluded_blocks_and_reports_unknown_js() {
    let dir = local_dir("cov-generated");
    fs::write(dir.join("a.js"), "let a = 1;\nlet b = 2;\n").unwrap();
    fs::write(dir.join("b.min.js"), "let c = 1;\n").unwrap();
    fs::write(
        dir.join("c.cjs"),
        "// Code generated by x. DO NOT EDIT.\nlet d = 1;\n",
    )
    .unwrap();
    fs::write(
        dir.join("r.info"),
        "SF:a.js\nDA:1,1\nDA:2,0\nend_of_record\nSF:b.min.js\nDA:1,1\nend_of_record\n\
         SF:c.cjs\nDA:2,1\nend_of_record\nSF:vendor/x.min.js\nDA:1,1\nend_of_record\n",
    )
    .unwrap();
    let args = ["coverage", "--path", ".", "--lcov", "r.info"];
    let out = local_run(&dir, &args, false);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json_of(&out);
    assert_eq!(v["files"].as_array().unwrap().len(), 1);
    assert_eq!(v["files"][0]["path"], "a.js");
    assert_eq!(v["total"]["lineCoverage"], 50.0);
    assert_eq!(
        v["scope"]["skipped"],
        serde_json::json!({"unsupported": {}, "generated": {".cjs": 1, ".js": 1}})
    );
    assert_eq!(v["unresolved"], serde_json::json!([]));

    fs::write(
        dir.join("r.info"),
        "SF:/elsewhere/x.js\nDA:1,1\nend_of_record\n",
    )
    .unwrap();
    let out = local_run(&dir, &args, false);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json_of(&out)["unresolved"][0]["path"], "/elsewhere/x.js");
}

/// Виключений тестовий ключ `--tests` лишається власником блока: однойменний кореневий файл
/// не отримує чужого покриття, а карта `generated` не враховує тестовий ключ.
#[test]
fn coverage_tests_option_keeps_excluded_test_key_as_owner() {
    let dir = local_dir("cov-generated-test-owner");
    fs::create_dir_all(dir.join("pkg")).unwrap();
    fs::write(dir.join("x.js"), "let a = 1;\n").unwrap();
    fs::write(dir.join("pkg/x.js"), "// @generated\nlet b = 1;\n").unwrap();
    fs::write(
        dir.join("pkg/report.info"),
        "SF:x.js\nDA:1,1\nend_of_record\n",
    )
    .unwrap();
    let out = local_run(
        &dir,
        &[
            "coverage",
            "--path",
            ".",
            "--lcov",
            "pkg/report.info",
            "--tests",
            "pkg",
        ],
        false,
    );
    let v = json_of(&out);
    assert_eq!(v["files"].as_array().unwrap().len(), 1);
    assert_eq!(v["files"][0]["path"], "x.js");
    assert_eq!(v["files"][0]["inReport"], false);
    assert_eq!(
        v["scope"]["skipped"],
        serde_json::json!({"unsupported": {}, "generated": {}})
    );
}

const EVIDENCE: &str = "tests/fixtures/test-evidence";

fn evidence_run(dir: &Path, home: &Path, operand: &std::ffi::OsStr) -> Command {
    let empty_path = dir.join("empty-path");
    fs::create_dir_all(&empty_path).unwrap();
    let mut cmd = outside_command(env!("CARGO_BIN_EXE_osavul"), dir, home);
    cmd.arg("test-evidence")
        .arg(operand)
        .env("PATH", empty_path);
    cmd
}

#[test]
fn test_evidence_delivers_facts_outside_git() {
    let parent = local_dir("te-ok");
    let dir = outside_dir(&parent, &parent, "work");
    fs::copy(
        format!("{EVIDENCE}/missing-b.json"),
        dir.join("missing-b.json"),
    )
    .unwrap();
    let operand = std::ffi::OsStr::new("missing-b.json");
    let first = evidence_run(&dir, &parent, operand).output().unwrap();
    let second = evidence_run(&dir, &parent, operand).output().unwrap();
    for out in [&first, &second] {
        assert_eq!(out.status.code(), Some(0));
        assert!(
            out.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(first.stdout, second.stdout);
    assert!(first.stdout.ends_with(b"\n") && !first.stdout.ends_with(b"\r\n"));
    assert_eq!(first.stdout.iter().filter(|b| **b == b'\n').count(), 1);
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(format!("{EVIDENCE}/missing-b.expected.json")).unwrap())
            .unwrap();
    assert_eq!(json_of(&first), expected);
}

#[test]
fn test_evidence_argument_forms_are_validated() {
    assert_usage_error(&["test-evidence"]);
    assert_usage_error(&["test-evidence", "a.json", "b.json"]);
}

#[test]
fn test_evidence_missing_file_named_like_flag_is_read_error() {
    let dir = local_dir("te-missing");
    let out = run_in(Some(&dir), &["test-evidence", "--help"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    // Після шляху йде непорожня причина ОС.
    let reason = stderr.trim_end().split_once("--help: ").map(|(_, r)| r);
    assert!(reason.is_some_and(|r| !r.is_empty()), "stderr: {stderr:?}");
}

#[test]
fn test_evidence_validation_error_keeps_kind_and_location() {
    let path = format!("{EVIDENCE}/conflicting-pair.json");
    let out = run(&["test-evidence", &path]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("conflicting-pair.json"), "{stderr}");
    assert!(stderr.contains("DuplicateObservation"), "{stderr}");
    assert!(stderr.contains("variants[0].results[2]"), "{stderr}");
}

#[test]
fn test_evidence_stdout_write_failure_is_fatal() {
    let path = format!("{EVIDENCE}/missing-b.json");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["test-evidence", &path]).stdout(writer);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let reason = stderr
        .trim_end()
        .strip_prefix("osavul: не вдалося записати звіт: ")
        .unwrap_or_else(|| panic!("неочікувана діагностика: {stderr}"));
    assert!(!reason.is_empty(), "порожня причина: {stderr}");
}

const FN_SRC: &str = "export function pick(a: number) { if (a) { return 1; } return a ? 2 : 3; }\n";

const FN_JS: &str = "export function pick(a) { if (a) { return 1; } return a ? 2 : 3; }\n";

fn functions_of(repo: &Repo, dir: &Path, args: &[&str]) -> Output {
    let mut all = vec!["functions"];
    all.extend_from_slice(args);
    repo.run(dir, &all)
}

fn find_file<'a>(v: &'a serde_json::Value, path: &str) -> &'a serde_json::Value {
    v["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == path)
        .unwrap_or_else(|| panic!("немає {path}: {v}"))
}

#[test]
fn functions_commit_forms_agree_and_ignore_later_changes() {
    let repo = Repo::new("fn-forms");
    repo.write("a.ts", FN_SRC.as_bytes());
    repo.write("dir/a b*.ts", FN_SRC.as_bytes());
    repo.write("run.ts", FN_SRC.as_bytes());
    repo.write(
        "lib.rs",
        b"pub fn f(x: u8) -> u8 { if x > 1 { 1 } else { 2 } }\n",
    );
    repo.write("x.js", FN_JS.as_bytes());
    repo.write("x.py", b"def f(): pass\n");
    repo.write("sub/keep", b"");
    repo.git(&["add", "-A"]);
    repo.git(&["update-index", "--chmod=+x", "run.ts"]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,sub.ts",
    ]);
    repo.git(&["commit", "-q", "-m", "one"]);
    let sha = repo.git(&["rev-parse", "HEAD"]);
    let sub = repo.root.join("dir");

    let full = functions_of(&repo, &repo.root, &[&sha]);
    assert_eq!(full.status.code(), Some(0));
    assert!(full.stderr.is_empty());
    let v = json_of(&full);
    assert_eq!(v["sha"], sha.as_str());
    assert_eq!(v["scope"]["input"], "git-tree");
    assert!(v["total"].is_null());
    let paths: Vec<&str> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["a.ts", "dir/a b*.ts", "lib.rs", "run.ts", "x.js"]);
    assert_eq!(
        v["scope"]["skipped"]["unsupported"],
        serde_json::json!({".py": 1})
    );

    repo.write("a.ts", b"const changed = 1;\n");
    repo.write("later.ts", b"function l() {}\n");
    repo.commit("two");
    repo.write("a.ts", b"function worktree() {}\n");
    assert_eq!(functions_of(&repo, &sub, &[&sha]).stdout, full.stdout);
    assert_eq!(
        functions_of(&repo, &repo.root, &["HEAD~1"]).stdout,
        full.stdout
    );

    for key in ["a.ts", "dir/a b*.ts", "run.ts", "lib.rs", "x.js"] {
        let one = functions_of(&repo, &sub, &[&sha, "--file", key]);
        assert_eq!(one.status.code(), Some(0), "{key}");
        assert!(one.stderr.is_empty());
        let o = json_of(&one);
        assert_eq!(o["sha"], sha.as_str());
        assert_eq!(o["scope"]["input"], "git-tree");
        assert_eq!(o["files"].as_array().unwrap().len(), 1);
        assert_eq!(o["files"][0], *find_file(&v, key), "{key}");
        // Точковий запит не бачить решти дерева: карти пропусків порожні.
        assert_eq!(
            o["scope"]["skipped"],
            serde_json::json!({"unsupported": {}, "generated": {}}),
            "{key}"
        );
    }

    // Успадковані режими pathspec Git не повинні ламати точний вибір.
    for var in [
        "GIT_ICASE_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        cmd.args(["functions", &sha, "--file", "a.ts"])
            .current_dir(&repo.root)
            .env(var, "1");
        isolate(&mut cmd, &repo.home);
        let one = cmd.output().unwrap();
        assert_eq!(one.status.code(), Some(0), "{var}: {}", stderr_of(&one));
        assert_eq!(json_of(&one)["files"][0], *find_file(&v, "a.ts"), "{var}");
    }

    let out = functions_of(&repo, &repo.root, &[&sha, "--file", "x.py"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("суфікс .py, кількість 1"), "{err}");
    assert!(!err.contains("немає звичайного файла"), "{err}");

    for key in [
        "missing.ts",
        "dir",
        "sub.ts",
        "./a.ts",
        "A.ts",
        "dir/*.ts",
        "sub",
        "",
    ] {
        let out = functions_of(&repo, &repo.root, &[&sha, "--file", key]);
        assert_eq!(out.status.code(), Some(2), "{key:?}");
        assert!(out.stdout.is_empty(), "{key:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("немає звичайного файла"), "{key:?}: {err}");
    }
    let out = functions_of(&repo, &repo.root, &["no-such-rev"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

// Анотований FN_SRC у JS-режимі дає неповний звіт; явне виключення — код 2 з діагностикою.
#[test]
fn functions_javascript_syntax_error_and_explicit_generated_file() {
    let repo = Repo::new("fn-js-modes");
    repo.write("ok.mjs", FN_JS.as_bytes());
    repo.write("bad.js", FN_SRC.as_bytes());
    repo.write("a.min.js", FN_JS.as_bytes());
    repo.write("g.cjs", b"// @generated\nfunction g() {}\n");
    repo.write("mod.cts", FN_SRC.as_bytes());
    let sha = repo.commit("one");

    let full = functions_of(&repo, &repo.root, &[&sha]);
    assert_eq!(full.status.code(), Some(1));
    let v = json_of(&full);
    assert_eq!(v["complete"], false);
    assert_eq!(
        v["scope"]["skipped"]["generated"],
        serde_json::json!({".cjs": 1, ".js": 1})
    );
    let bad = find_file(&v, "bad.js");
    assert!(bad["functions"].is_null() && bad["outside"].is_null());
    assert_eq!(bad["error"], "syntax-error");
    assert_eq!(find_file(&v, "mod.cts")["functions"][0]["name"], "pick");
    assert_eq!(find_file(&v, "ok.mjs")["functions"][0]["name"], "pick");
    assert!(v["files"].as_array().unwrap().iter().all(|f| {
        let p = f["path"].as_str().unwrap();
        p != "a.min.js" && p != "g.cjs"
    }));

    let one = functions_of(&repo, &repo.root, &[&sha, "--file", "bad.js"]);
    assert_eq!(one.status.code(), Some(1));
    assert_eq!(json_of(&one)["files"][0]["error"], "syntax-error");

    for key in ["a.min.js", "g.cjs"] {
        let out = functions_of(&repo, &repo.root, &[&sha, "--file", key]);
        assert_eq!(out.status.code(), Some(2), "{key}");
        assert!(out.stdout.is_empty(), "{key}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(key) && err.contains("кількість 1"), "{err}");
    }
    let err = functions_of(&repo, &repo.root, &[&sha, "--file", "g.cjs"]).stderr;
    assert!(String::from_utf8_lossy(&err).contains("суфікс .cjs"));

    let local = repo.run(&repo.root, &["functions", "--path", "ok.mjs"]);
    assert_eq!(local.status.code(), Some(0));
    assert_eq!(json_of(&local)["files"][0]["functions"][0]["name"], "pick");
}

const FN_TEST_FN: &str = "#[test]\nfn t(x: u8) { if x > 1 { 1 } else { 2 }; }\n";

fn fn_record(sha: Option<&str>, input: &str, complete: bool, files: &[&str]) -> String {
    let sha = sha.map_or("null".to_string(), |s| format!("\"{s}\""));
    format!(
        "{{\"sha\":{sha},\"source\":\"osavul\",\"methodologies\":[{{\"id\":\"ts-functions\",\"version\":1}},{{\"id\":\"js-functions\",\"version\":1}},{{\"id\":\"rust-functions\",\"version\":1}}],\"scope\":{{\"input\":\"{input}\",\"entries\":\"regular-files\",\"suffixes\":[\".ts\",\".tsx\",\".mts\",\".cts\",\".js\",\".jsx\",\".mjs\",\".cjs\",\".rs\"],\"skipped\":{{\"unsupported\":{{}},\"generated\":{{}}}}}},\"complete\":{complete},\"files\":[{}]}}\n",
        files.join(",")
    )
}

const FN_BAD: &str =
    "{\"path\":\"bad.rs\",\"functions\":null,\"outside\":null,\"error\":\"syntax-error\"}";
const FN_OK: &str = "{\"path\":\"ok.rs\",\"functions\":[{\"name\":\"t\",\"nameAt\":{\"line\":2,\"col\":4},\"start\":{\"line\":2,\"col\":1},\"body\":{\"from\":{\"line\":2,\"col\":13},\"to\":{\"line\":2,\"col\":43}},\"cyclomatic\":2,\"cognitive\":2,\"nesting\":1,\"lines\":1,\"params\":1}],\"outside\":{\"cyclomatic\":0,\"cognitive\":0}}";

// Закріплює байти трьох форм `functions` на малому змішаному вході: Rust-функція з `#[test]`
// лишається в звіті, а помилка сусіднього файла дає код 1.
#[test]
fn functions_forms_keep_exact_bytes_with_test_function_and_broken_neighbour() {
    let repo = Repo::new("fn-exact");
    repo.write("ok.rs", FN_TEST_FN.as_bytes());
    repo.write("bad.rs", b"fn (");
    let sha = repo.commit("one");

    let full = functions_of(&repo, &repo.root, &[&sha]);
    assert_eq!(full.status.code(), Some(1));
    assert!(full.stderr.is_empty());
    let expected = fn_record(Some(&sha), "git-tree", false, &[FN_BAD, FN_OK]);
    assert_eq!(String::from_utf8(full.stdout).unwrap(), expected);

    let one = functions_of(&repo, &repo.root, &[&sha, "--file", "ok.rs"]);
    assert_eq!(one.status.code(), Some(0));
    assert!(one.stderr.is_empty());
    let expected = fn_record(Some(&sha), "git-tree", true, &[FN_OK]);
    assert_eq!(String::from_utf8(one.stdout).unwrap(), expected);

    let local = repo.run(&repo.root, &["functions", "--path", "ok.rs"]);
    assert_eq!(local.status.code(), Some(0));
    assert!(local.stderr.is_empty());
    let expected = fn_record(None, "file", true, &[FN_OK]);
    assert_eq!(String::from_utf8(local.stdout).unwrap(), expected);
}

#[test]
fn functions_symlink_key_is_rejected_and_unreadable_blob_is_per_file() {
    let repo = Repo::new("fn-blob");
    repo.write("a.ts", FN_SRC.as_bytes());
    repo.write("b.ts", b"function b() { return 2; }\n");
    repo.write("c.ts", b"function c() { if (1) { return 3; } }\n");
    repo.git(&["add", "-A"]);
    let target = repo.home.join("link-target");
    fs::write(&target, b"a.ts").unwrap();
    let link = repo.git(&["hash-object", "-w", target.to_str().unwrap()]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{link},link.ts"),
    ]);
    repo.git(&["commit", "-q", "-m", "one"]);
    let out = functions_of(&repo, &repo.root, &["HEAD", "--file", "link.ts"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());

    let oid = repo.git(&["rev-parse", "HEAD:b.ts"]);
    let obj = repo.loose_object(&oid);
    make_writable(&obj);
    fs::write(&obj, b"not a zlib stream").unwrap();

    // Повний звіт неповний, а вибір іншого файла не торкається зіпсованого об'єкта.
    let full = functions_of(&repo, &repo.root, &["HEAD"]);
    assert_eq!(full.status.code(), Some(1));
    assert!(full.stderr.is_empty());
    let v = json_of(&full);
    assert_eq!(v["complete"], false);
    let b = find_file(&v, "b.ts");
    assert!(b["functions"].is_null() && b["outside"].is_null());
    assert_eq!(b["error"], "read-error");
    assert!(find_file(&v, "c.ts")["error"].is_null());
    assert_eq!(
        full.stdout,
        functions_of(&repo, &repo.root, &["HEAD"]).stdout
    );

    let bad = functions_of(&repo, &repo.root, &["HEAD", "--file", "b.ts"]);
    assert_eq!(bad.status.code(), Some(1));
    assert_eq!(json_of(&bad)["files"][0], *b);
    let good = functions_of(&repo, &repo.root, &["HEAD", "--file", "a.ts"]);
    assert_eq!(good.status.code(), Some(0));
    assert_eq!(json_of(&good)["complete"], true);
    assert_eq!(json_of(&good)["files"][0], *find_file(&v, "a.ts"));
}

#[cfg(unix)]
#[test]
fn functions_file_key_matches_raw_bytes() {
    let repo = Repo::new("fn-bytes");
    let blob = repo.git_stdin(&["hash-object", "-w", "--stdin"], b"function f() {}\n");
    let mut info = format!("100644 {blob}\t").into_bytes();
    info.extend_from_slice(b"d\xffir/\xff.ts\n");
    repo.git_stdin(&["update-index", "--add", "--index-info"], &info);
    repo.git(&["commit", "-q", "-m", "bytes"]);
    use std::os::unix::ffi::OsStringExt;
    let key = std::ffi::OsString::from_vec(b"d\xffir/\xff.ts".to_vec());
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["functions", "HEAD", "--file"])
        .arg(&key)
        .current_dir(&repo.root);
    isolate(&mut cmd, &repo.home);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert!(v["files"][0]["path"].is_null());
    assert_eq!(
        v["files"][0]["pathBytes"],
        "64ff6972 2fff2e7473".replace(' ', "")
    );
}

#[test]
fn functions_file_ignores_missing_unrelated_tree() {
    let repo = Repo::new("fn-partial");
    repo.write("a.ts", b"function f() {}\n");
    repo.write("other/b.ts", b"function g() {}\n");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "x"]);
    // Імітує частковий клон: дерево сусідньої теки відсутнє локально.
    let tree = repo.git(&["rev-parse", "HEAD:other"]);
    let tree = tree.trim();
    let obj = repo
        .root
        .join(".git/objects")
        .join(&tree[..2])
        .join(&tree[2..]);
    let mut perm = fs::metadata(&obj).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    fs::set_permissions(&obj, perm).unwrap();
    fs::remove_file(&obj).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["functions", "HEAD", "--file", "a.ts"])
        .current_dir(&repo.root);
    isolate(&mut cmd, &repo.home);
    let out = cmd.output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json_of(&out);
    assert_eq!(v["files"].as_array().unwrap().len(), 1);
    assert_eq!(v["scope"]["skipped"]["unsupported"], serde_json::json!({}));
}

#[test]
fn functions_local_file_and_directory_work_without_git() {
    let root = local_dir("fn-local");
    let dir = outside_dir(&root, &root, "work");
    fs::write(dir.join("a.ts"), FN_SRC).unwrap();
    fs::write(dir.join("b.rs"), "fn f(x: u8) { if x > 1 {} }\n").unwrap();
    fs::create_dir_all(dir.join("node_modules")).unwrap();
    fs::write(dir.join("node_modules/n.ts"), FN_SRC).unwrap();
    fs::create_dir_all(dir.join("target")).unwrap();
    fs::write(dir.join("target/t.rs"), "fn t() {}\n").unwrap();
    fs::write(dir.join("target/t.ts"), FN_SRC).unwrap();
    let empty = root.join("empty-path");
    fs::create_dir_all(&empty).unwrap();
    for (arg, input, keys) in [
        ("a.ts", "file", vec!["a.ts"]),
        ("b.rs", "file", vec!["b.rs"]),
        (".", "directory", vec!["a.ts", "b.rs", "target/t.ts"]),
    ] {
        let run = || {
            let mut cmd = outside_command(env!("CARGO_BIN_EXE_osavul"), &dir, &root);
            cmd.args(["functions", "--path", arg]).env("PATH", &empty);
            cmd.output().unwrap()
        };
        let first = run();
        assert_eq!(first.status.code(), Some(0), "{arg}");
        assert!(first.stderr.is_empty());
        assert_eq!(first.stdout, run().stdout);
        let v = json_of(&first);
        assert!(v["sha"].is_null());
        assert_eq!(v["scope"]["input"], input);
        assert_eq!(v["complete"], true);
        let got: Vec<&str> = v["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["path"].as_str().unwrap())
            .collect();
        assert_eq!(got, keys, "{arg}");
    }
    let out = local_run(&dir, &["functions", "--path", "missing"], false);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
}

// Виявляє аварійне завершення на глибоких входах нової команди й втрату сусіднього файла.
#[test]
fn functions_deep_rust_gets_scores_or_nesting_limit() {
    let dir = local_dir("fn-deep");
    fs::write(dir.join("a-ok.rs"), deep_forms(100)[0].1.as_bytes()).unwrap();
    fs::write(dir.join("b-big.rs"), deep_forms(200)[0].1.as_bytes()).unwrap();
    fs::write(dir.join("z-next.rs"), "fn z() {}\n").unwrap();
    let args = ["functions", "--path", "."];
    let out = local_run(&dir, &args, false);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    let ok = find_file(&v, "a-ok.rs");
    assert!(ok["error"].is_null());
    assert_eq!(ok["functions"].as_array().unwrap().len(), 1);
    let big = find_file(&v, "b-big.rs");
    assert_eq!(big["error"], "nesting-limit");
    assert!(big["functions"].is_null() && big["outside"].is_null());
    assert_eq!(find_file(&v, "z-next.rs")["functions"][0]["name"], "z");
    assert_eq!(out.stdout, local_run(&dir, &args, false).stdout);
}

#[test]
fn functions_stdout_write_failure_is_fatal() {
    let repo = Repo::new("fn-pipe");
    repo.write("a.ts", FN_SRC.as_bytes());
    repo.commit("one");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["functions", "HEAD"]).current_dir(&repo.root);
    isolate(&mut cmd, &repo.home);
    cmd.stdout(writer);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with("osavul: не вдалося записати звіт: "),
        "{stderr}"
    );
}

#[test]
fn hotspots_argument_forms_are_validated() {
    for args in [
        &["hotspots"][..],
        &["hotspots", "--days", "5", "HEAD"],
        &["hotspots", "HEAD", "--days"],
        &["hotspots", "HEAD", "--days", "0"],
        &["hotspots", "HEAD", "--limit", "-1"],
        &["hotspots", "HEAD", "--limit", "1.5"],
        &["hotspots", "HEAD", "--days", "18446744073709551616"],
        &["hotspots", "HEAD", "--days", "1", "--days", "2"],
        &["hotspots", "HEAD", "--limit", "1", "--limit", "2"],
        &["hotspots", "HEAD", "--path", "a.ts"],
        &["hotspots", "HEAD", "--file", "a.ts"],
        &["hotspots", "--path", "a"],
        &["hotspots", "HEAD", "extra"],
        &["hotspots", "HEAD", "--changes-level"],
        &["hotspots", "HEAD", "--changes-level", "files"],
        &[
            "hotspots",
            "HEAD",
            "--changes-level",
            "file",
            "--changes-level",
            "function",
        ],
    ] {
        assert_usage_error(args);
    }
    let bad = invalid_text_arg("", "");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["hotspots"]).arg(&bad);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn hotspots_fatal_failures_leave_stdout_empty() {
    let repo = Repo::new("hs-fatal");
    repo.write("a.ts", FN_SRC.as_bytes());
    repo.commit("one");
    let out = repo.run(&repo.root, &["hotspots", "no-such-rev"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
    // Межа вікна поза діапазоном i64 — відмова, а не інше число.
    let out = repo.run(
        &repo.root,
        &["hotspots", "HEAD", "--days", "18446744073709551615"],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
}

const HS_SIMPLE: &str = "export function f(x: boolean) { if (x) { return 1; } return 0; }\n\
export function g(y: boolean) { if (y) { return 2; } return 0; }\n\
export function z() { return VERSION; }\n";
const HS_COMPLEX: &str =
    "export function h(a: boolean, b: boolean) { if (a) { if (b) { return 1; } } return 0; }\n";
const HS_TESTY: &str =
    "export function t(a: boolean, b: boolean) { if (a) { if (b) { return 1; } } return 0; }\n";

/// a.ts змінюється чотири рази, b.ts — один; тестові та схожі на них файли мають складні функції.
fn hotspots_repo(name: &str) -> Repo {
    let repo = Repo::new(name);
    repo.write(
        "a.ts",
        format!("const VERSION = 1;\n{HS_SIMPLE}").as_bytes(),
    );
    repo.write("b.ts", HS_COMPLEX.as_bytes());
    for path in [
        "a.test.ts",
        "src/b.spec.tsx",
        "tests/x.ts",
        "pkg/test/x.ts",
        "pkg/__tests__/x.ts",
    ] {
        repo.write(path, HS_TESTY.as_bytes());
    }
    repo.write(
        "tests/it.rs",
        b"fn it(a: bool, b: bool) { if a { if b { return; } } }\n",
    );
    for path in ["contest/x.ts", "src/tests.ts", "latest.ts"] {
        repo.write(path, HS_TESTY.as_bytes());
    }
    repo.write(
        "lib.rs",
        b"fn plain(a: bool) { if a { return; } }\n\
#[test]\nfn direct(a: bool) { if a { return; } }\n\
#[cfg(test)]\nmod tests { fn inner(a: bool) { if a { return; } } }\n\
fn after(a: bool, b: bool) { if a { if b { return; } } }\n",
    );
    repo.commit("c1");
    for n in 2..=4 {
        let v = format!("const VERSION = {n};\n{HS_SIMPLE}");
        repo.write("a.ts", v.as_bytes());
        repo.commit(&format!("c{n}"));
    }
    repo
}

fn fields(v: &serde_json::Value) -> Vec<(String, u64, u64)> {
    v["hotspots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                format!(
                    "{}:{}",
                    h["path"].as_str().unwrap(),
                    h["name"].as_str().unwrap()
                ),
                h["changes"].as_u64().unwrap(),
                h["score"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn hotspots_rank_by_frequency_weighted_complexity() {
    let repo = hotspots_repo("hs-rank");
    let out = repo.run(&repo.root, &["hotspots", "HEAD"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert_eq!(out.stdout.last(), Some(&b'\n'));
    assert_eq!(out.stdout.iter().filter(|b| **b == b'\n').count(), 1);
    let v = json_of(&out);
    // `serde_json::Value` упорядковує ключі, тому порядок полів перевіряємо за сирими байтами.
    let text = String::from_utf8(out.stdout.clone()).unwrap();
    let mut last = 0;
    for key in [
        "sha",
        "source",
        "methodologies",
        "scope",
        "complete",
        "window",
        "ranked",
        "hotspots",
        "unparsed",
    ] {
        let at = text.find(&format!("\"{key}\":")).unwrap();
        assert!(at >= last, "{key}");
        last = at;
    }
    assert_eq!(v["sha"], repo.git(&["rev-parse", "HEAD"]));
    assert_eq!(v["complete"], true);
    assert_eq!(v["unparsed"], serde_json::json!([]));
    assert_eq!(
        v["methodologies"],
        serde_json::json!([
            {"id": "ts-functions", "version": 1},
            {"id": "js-functions", "version": 1},
            {"id": "rust-functions", "version": 1},
            {"id": "hotspots", "version": 1}
        ])
    );
    assert_eq!(v["window"]["days"], 90);
    assert_eq!(v["window"]["commits"], 4);
    assert_eq!(
        v["window"]["to"].as_i64().unwrap() - v["window"]["from"].as_i64().unwrap(),
        90 * 86_400
    );
    // Нулі, тестові шляхи, `#[test]` і `#[cfg(test)]` відсутні; схожі звичайні імена лишаються.
    // f і g — рівні за score і cognitive, тож їх розрізняє позиція; lib.rs має одну зміну.
    assert_eq!(
        fields(&v),
        [
            ("a.ts:f".to_string(), 4, 4),
            ("a.ts:g".to_string(), 4, 4),
            ("b.ts:h".to_string(), 1, 3),
            ("contest/x.ts:t".to_string(), 1, 3),
            ("latest.ts:t".to_string(), 1, 3),
            ("lib.rs:after".to_string(), 1, 3),
            ("src/tests.ts:t".to_string(), 1, 3),
            ("lib.rs:plain".to_string(), 1, 1),
        ]
    );
    assert_eq!(v["ranked"], 8);
    assert_eq!(v["hotspots"][0]["cognitive"], 1);
    assert_eq!(v["hotspots"][2]["cognitive"], 3);

    let explicit = repo.run(
        &repo.root,
        &["hotspots", "HEAD", "--limit", "20", "--days", "90"],
    );
    assert_eq!(explicit.stdout, out.stdout);
    let again = repo.run(&repo.root, &["hotspots", "HEAD"]);
    assert_eq!(again.stdout, out.stdout);
    let cut = json_of(&repo.run(&repo.root, &["hotspots", "HEAD", "--limit", "2"]));
    assert_eq!(cut["ranked"], 8);
    assert_eq!(cut["hotspots"].as_array().unwrap().len(), 2);

    let functions = json_of(&repo.run(&repo.root, &["functions", "HEAD"]));
    for hot in v["hotspots"].as_array().unwrap() {
        let file = functions["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == hot["path"])
            .unwrap();
        let record = file["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["nameAt"] == hot["nameAt"])
            .unwrap();
        for key in [
            "name",
            "nameAt",
            "start",
            "body",
            "cyclomatic",
            "cognitive",
            "nesting",
            "lines",
            "params",
        ] {
            assert_eq!(record[key], hot[key], "{key}");
        }
        assert_eq!(
            hot["score"].as_u64().unwrap(),
            hot["cognitive"].as_u64().unwrap() * hot["changes"].as_u64().unwrap()
        );
    }
}

#[test]
fn hotspots_report_partial_results_and_raw_paths() {
    let repo = hotspots_repo("hs-partial");
    let bad = repo.git_stdin(&["hash-object", "-w", "--stdin"], b"function (");
    let ok = repo.git_stdin(&["hash-object", "-w", "--stdin"], HS_COMPLEX.as_bytes());
    let mut info = Vec::new();
    for (blob, path) in [
        (&bad, &b"z-bad.ts"[..]),
        (&bad, b"tests/bad.ts"),
        (&bad, b"bad\xff.ts"),
        (&ok, b"d\xffir/\xff.ts"),
    ] {
        info.extend_from_slice(format!("100644 {blob}\t").as_bytes());
        info.extend_from_slice(path);
        info.push(b'\n');
    }
    repo.git_stdin(&["update-index", "--add", "--index-info"], &info);
    repo.git(&["commit", "-q", "-m", "raw"]);
    let out = repo.run(&repo.root, &["hotspots", "HEAD", "--limit", "100"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    assert_eq!(
        v["unparsed"],
        serde_json::json!([
            {"path": null, "pathBytes": "626164ff2e7473", "error": "syntax-error"},
            {"path": "tests/bad.ts", "error": "syntax-error"},
            {"path": "z-bad.ts", "error": "syntax-error"},
        ])
    );
    let raw = v["hotspots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["path"].is_null())
        .unwrap();
    assert_eq!(raw["pathBytes"], "64ff6972 2fff2e7473".replace(' ', ""));
    assert_eq!(raw["changes"], 1);
    assert_eq!(v["ranked"], 9);
}

#[test]
fn hotspots_empty_report_is_complete() {
    let repo = Repo::new("hs-empty");
    repo.write("a.ts", b"export function f() { return 1; }\n");
    repo.commit("one");
    let out = repo.run(&repo.root, &["hotspots", "HEAD"]);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(v["ranked"], 0);
    assert_eq!(v["hotspots"], serde_json::json!([]));
    assert_eq!(v["unparsed"], serde_json::json!([]));
    assert_eq!(v["window"]["commits"], 1);
}

#[test]
fn hotspots_function_level_publishes_level_methodology_and_empty_issues() {
    let repo = hotspots_repo("hs-fn-level");
    let default = repo.run(&repo.root, &["hotspots", "HEAD", "--limit", "100"]);
    let explicit = repo.run(
        &repo.root,
        &[
            "hotspots",
            "HEAD",
            "--changes-level",
            "file",
            "--limit",
            "100",
        ],
    );
    assert_eq!(default.status.code(), Some(0));
    assert_eq!(explicit.status.code(), Some(0));
    // Явний `file` відрізняється від типового звіту лише полем рівня.
    let expected = String::from_utf8(default.stdout.clone()).unwrap().replacen(
        "\"complete\":true,",
        "\"complete\":true,\"changesLevel\":\"file\",",
        1,
    );
    assert_eq!(String::from_utf8(explicit.stdout).unwrap(), expected);
    assert!(!expected.contains("historyIssues"));

    let args = [
        "hotspots",
        "HEAD",
        "--changes-level",
        "function",
        "--limit",
        "100",
    ];
    let out = repo.run(&repo.root, &args);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert!(out.stdout.ends_with(b"\n"));
    let v = json_of(&out);
    assert_eq!(v["changesLevel"], "function");
    assert_eq!(v["complete"], true);
    assert_eq!(v["historyIssues"], serde_json::json!([]));
    assert_eq!(
        v["methodologies"][3],
        serde_json::json!({"id": "hotspots-function", "version": 1})
    );
    let text = String::from_utf8(out.stdout.clone()).unwrap();
    let at = |key: &str| text.find(&format!("\"{key}\":")).unwrap();
    assert!(at("complete") < at("changesLevel"));
    assert!(at("changesLevel") < at("window"));
    assert!(at("unparsed") < at("historyIssues"));
    // a.ts змінювався чотири рази, але функції f і g лише створено: чотири зміни файла не діють.
    for h in v["hotspots"].as_array().unwrap() {
        assert_eq!(h["changes"], 1, "{h}");
        assert_eq!(h["score"], h["cognitive"]);
    }
    let again = repo.run(&repo.root, &args);
    assert_eq!(again.stdout, out.stdout);

    let all = v["hotspots"].as_array().unwrap().len();
    assert!(all >= 2);
    let cut = json_of(&repo.run(
        &repo.root,
        &[
            "hotspots",
            "HEAD",
            "--changes-level",
            "function",
            "--limit",
            "1",
        ],
    ));
    assert_eq!(cut["ranked"], all);
    assert_eq!(cut["hotspots"].as_array().unwrap().len(), 1);
}

/// Колізія імені після переписування дає адресну діагностику, а незалежна функція зберігає
/// точний підрахунок; сирі шляхи йдуть за конвенцією `pathBytes`.
#[test]
fn hotspots_rank_javascript_family_and_skip_its_test_paths() {
    const JS: &str = "function f(x, y) { if (x) { if (y) { return 1; } } return 0; }\n";
    let repo = Repo::new("hs-js");
    repo.write("a.js", JS.as_bytes());
    repo.write(
        "m.mts",
        JS.replace("(x, y)", "(x: boolean, y: boolean)").as_bytes(),
    );
    for path in [
        "a.test.js",
        "b.spec.jsx",
        "c.test.mjs",
        "d.spec.cjs",
        "tests/e.js",
        "pkg/__tests__/f.cts",
    ] {
        repo.write(path, JS.as_bytes());
    }
    repo.write("bundle.min.js", JS.as_bytes());
    repo.commit("c1");
    repo.write("a.js", format!("// 2\n{JS}").as_bytes());
    repo.commit("c2");
    for level in ["file", "function"] {
        let out = repo.run(&repo.root, &["hotspots", "HEAD", "--changes-level", level]);
        assert_eq!(out.status.code(), Some(0), "{level}");
        assert!(out.stderr.is_empty());
        let v = json_of(&out);
        assert_eq!(v["complete"], true);
        assert_eq!(
            v["scope"]["skipped"],
            serde_json::json!({"unsupported": {}, "generated": {".js": 1}})
        );
        let paths: Vec<&str> = v["hotspots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["a.js", "m.mts"], "{level}");
        assert_eq!(
            repo.run(&repo.root, &["hotspots", "HEAD", "--changes-level", level])
                .stdout,
            out.stdout
        );
    }
}

#[test]
fn hotspots_function_history_crosses_js_ts_but_not_generated_versions() {
    const JS: &str = "function f(x, y) { if (x) { if (y) { return 1; } } return 0; }\n";
    let repo = Repo::new("hs-js-history");
    repo.write("old.js", JS.as_bytes());
    repo.write("gen.min.js", JS.as_bytes());
    repo.commit("c1");
    repo.git(&["mv", "old.js", "new.mjs"]);
    repo.git(&["mv", "gen.min.js", "gen.js"]);
    repo.git(&["commit", "-q", "-m", "c2"]);
    let out = repo.run(
        &repo.root,
        &["hotspots", "HEAD", "--changes-level", "function"],
    );
    assert_eq!(out.status.code(), Some(1));
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    let ranked: Vec<&str> = v["hotspots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["path"].as_str().unwrap())
        .collect();
    // Чисте доведене перейменування JS → MJS не додає зміни: лише створення.
    assert_eq!(ranked, ["new.mjs"]);
    assert_eq!(v["hotspots"][0]["changes"], 1);
    let issues = v["historyIssues"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["path"], "gen.js");
    assert_eq!(issues[0]["historicalPath"], "gen.min.js");
    assert_eq!(issues[0]["reason"], "generated");
}

#[test]
fn hotspots_function_level_reports_ambiguity_and_keeps_independent_ranking() {
    let repo = Repo::new("hs-fn-issue");
    let body = |name: &str, n: u32| {
        format!(
            "export function {name}(a: boolean, b: boolean) {{ if (a) {{ if (b) {{ return {n}; }} }} return 0; }}\n"
        )
    };
    let put_raw = |content: &str| {
        let blob = repo.git_stdin(&["hash-object", "-w", "--stdin"], content.as_bytes());
        let info = [
            format!("100644 {blob}\t").into_bytes(),
            b"d\xffir/\xff.ts\n".to_vec(),
        ]
        .concat();
        repo.git_stdin(&["update-index", "--add", "--index-info"], &info);
    };
    repo.write("keep.ts", body("keep", 1).as_bytes());
    put_raw(&body("old", 1));
    repo.git(&["add", "keep.ts"]);
    repo.git(&["commit", "-q", "-m", "one"]);
    let parent = repo.git(&["rev-parse", "HEAD"]);
    repo.write("keep.ts", body("keep", 2).as_bytes());
    put_raw(&body("renamed", 2));
    repo.git(&["add", "keep.ts"]);
    repo.git(&["commit", "-q", "-m", "two"]);
    let child = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    let parent = parent.trim().to_string();

    let args = ["hotspots", "HEAD", "--changes-level", "function"];
    let out = repo.run(&repo.root, &args);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    assert_eq!(v["ranked"], 1);
    assert_eq!(v["hotspots"][0]["path"], "keep.ts");
    assert_eq!(v["hotspots"][0]["changes"], 2);
    assert_eq!(
        v["hotspots"][0]["score"].as_u64().unwrap(),
        2 * v["hotspots"][0]["cognitive"].as_u64().unwrap()
    );
    let issues = v["historyIssues"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    let issue = &issues[0];
    assert!(issue["path"].is_null());
    assert_eq!(issue["pathBytes"], "64ff6972 2fff2e7473".replace(' ', ""));
    assert!(issue["historicalPath"].is_null());
    assert_eq!(issue["historicalPathBytes"], issue["pathBytes"]);
    assert_eq!(issue["nameAt"]["line"], 1);
    assert_eq!(issue["child"], child);
    assert_eq!(issue["parent"], parent);
    assert_eq!(issue["reason"], "ambiguous-match");
    let limited = json_of(&repo.run(&repo.root, &[&args[..], &["--limit", "1"]].concat()));
    assert_eq!(limited["historyIssues"], v["historyIssues"]);
    assert_eq!(repo.run(&repo.root, &args).stdout, out.stdout);
}

#[test]
fn hotspots_stdout_write_failure_is_fatal() {
    let repo = hotspots_repo("hs-pipe");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
    cmd.args(["hotspots", "HEAD"]).current_dir(&repo.root);
    isolate(&mut cmd, &repo.home);
    cmd.stdout(writer);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with("osavul: не вдалося записати звіт: "),
        "{stderr}"
    );
}

// --- Історія файлів: справжній Git на межі процесу ---

const HS_DAY: i64 = 86_400;
const HS_EPOCH: i64 = 1_700_000_000;

/// Коміт із явною датою комітера; дата автора навмисно інша: вона не повинна впливати на вікно.
fn commit_at(repo: &Repo, msg: &str, committed: i64) -> String {
    repo.git(&["add", "-A"]);
    let mut cmd = Command::new("git");
    cmd.args(["commit", "-q", "-m", msg])
        .current_dir(&repo.root);
    isolate(&mut cmd, &repo.home);
    cmd.env("GIT_COMMITTER_DATE", format!("{committed} +0000"))
        .env("GIT_AUTHOR_DATE", "2001-01-01T00:00:00Z");
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    repo.git(&["rev-parse", "HEAD"])
}

/// Складна функція `h` (cognitive 3) у файлі, який змінюється разом із `tag`.
fn hs_ver(tag: &str) -> Vec<u8> {
    format!("// {tag}\n{HS_COMPLEX}").into_bytes()
}

fn padded(tag: &str, edits: &[usize]) -> Vec<u8> {
    let mut s = String::new();
    for k in 0..12 {
        if edits.contains(&k) {
            s.push_str(&format!("// {tag} edited {k}\n"));
        } else {
            s.push_str(&format!("// {tag} line {k}\n"));
        }
    }
    s.push_str(HS_COMPLEX);
    s.into_bytes()
}

fn changes_of(v: &serde_json::Value) -> std::collections::BTreeMap<String, u64> {
    v["hotspots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["path"].as_str().unwrap_or_default().to_string(),
                h["changes"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn hs_changes(repo: &Repo, args: &[&str]) -> std::collections::BTreeMap<String, u64> {
    let out = repo.run(&repo.root, args);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    changes_of(&json_of(&out))
}

fn map(items: &[(&str, u64)]) -> std::collections::BTreeMap<String, u64> {
    items.iter().map(|(p, n)| (p.to_string(), *n)).collect()
}

fn hs_fn_text(n: u32) -> Vec<u8> {
    format!(
        "export function k(a: boolean, b: boolean) {{ if (a) {{ if (b) {{ return {n}; }} }} return 0; }}\n"
    )
    .into_bytes()
}

#[test]
fn hotspots_window_uses_committer_dates_and_walks_past_older_descendants() {
    let repo = Repo::new("hs-window");
    let t = |days: i64| HS_EPOCH + days * HS_DAY;
    // Дати йдуть не по порядку: q старший за вікно, але його предок p і нащадок s у вікні.
    repo.write("a.ts", &hs_ver("root"));
    repo.write("f.ts", &hs_fn_text(0));
    commit_at(&repo, "r", t(0));
    repo.write("a.ts", &hs_ver("b"));
    repo.write("f.ts", &hs_fn_text(1));
    commit_at(&repo, "b", t(10));
    repo.write("a.ts", &hs_ver("p"));
    repo.write("f.ts", &hs_fn_text(2));
    commit_at(&repo, "p", t(15));
    repo.write("a.ts", &hs_ver("q"));
    repo.write("f.ts", &hs_fn_text(3));
    commit_at(&repo, "q", t(5));
    repo.write("other.txt", b"x");
    commit_at(&repo, "u", t(16));
    repo.write("a.ts", &hs_ver("s"));
    repo.write("f.ts", &hs_fn_text(4));
    commit_at(&repo, "s", t(30));
    repo.write("a.ts", &hs_ver("tip"));
    repo.write("f.ts", &hs_fn_text(5));
    let tip = commit_at(&repo, "tip", t(20));
    let args = ["hotspots", tip.as_str(), "--days", "10"];
    let fn_args = [&args[..], &["--changes-level", "function"]].concat();
    let out = repo.run(&repo.root, &args);
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    let window = serde_json::json!({"days": 10, "from": t(10), "to": t(20), "commits": 5});
    assert_eq!(v["window"], window);
    // b (рівно на межі), p, s (пізніший за `to`) і tip; створення r і коміт q поза вікном.
    assert_eq!(changes_of(&v), map(&[("a.ts", 4), ("f.ts", 4)]));

    // Той самий граф і те саме вікно на рівні функцій; текст `h` у a.ts не змінювався.
    let fout = repo.run(&repo.root, &fn_args);
    assert_eq!(fout.status.code(), Some(0), "{}", stderr_of(&fout));
    let fv = json_of(&fout);
    assert_eq!(fv["window"], window);
    assert_eq!(changes_of(&fv), map(&[("f.ts", 4)]));
    assert_eq!(fv["ranked"], 1);
    assert_eq!(fv["historyIssues"], serde_json::json!([]));

    repo.write("a.ts", &hs_ver("later"));
    commit_at(&repo, "later", t(400));
    assert_eq!(repo.run(&repo.root, &args).stdout, out.stdout);
    assert_eq!(repo.run(&repo.root, &fn_args).stdout, fout.stdout);
}

#[test]
fn hotspots_count_creation_rename_copy_mode_and_recreated_path() {
    let repo = Repo::new("hs-events");
    for (p, tag) in [
        ("ren.ts", "ren"),
        ("mv.ts", "mv"),
        ("cp.ts", "cp"),
        ("mode.ts", "mode"),
        ("del.ts", "del-old"),
    ] {
        repo.write(p, &padded(tag, &[]));
    }
    commit_at(&repo, "c1", HS_EPOCH);
    repo.git(&["mv", "ren.ts", "ren2.ts"]);
    commit_at(&repo, "pure rename", HS_EPOCH + 1);
    repo.git(&["mv", "mv.ts", "mv2.ts"]);
    repo.write("mv2.ts", &padded("mv", &[3]));
    commit_at(&repo, "rename with edit", HS_EPOCH + 2);
    repo.write("copy.ts", &padded("cp", &[]));
    commit_at(&repo, "copy", HS_EPOCH + 3);
    repo.git(&["update-index", "--chmod=+x", "mode.ts"]);
    repo.git(&["commit", "-q", "-m", "mode only"]);
    repo.git(&["rm", "-q", "del.ts"]);
    commit_at(&repo, "delete", HS_EPOCH + 5);
    repo.write("del.ts", &padded("del-new", &[]));
    commit_at(&repo, "recreate", HS_EPOCH + 6);
    repo.write("ren2.ts", &padded("ren", &[5]));
    commit_at(&repo, "edit", HS_EPOCH + 7);
    assert_eq!(
        hs_changes(
            &repo,
            &["hotspots", "HEAD", "--days", "36500", "--limit", "100"]
        ),
        map(&[
            ("copy.ts", 1),
            ("cp.ts", 1),
            ("del.ts", 1),
            ("mode.ts", 1),
            ("mv2.ts", 2),
            ("ren2.ts", 2),
        ])
    );
}

#[test]
fn hotspots_inexact_rename_with_candidates_ignores_git_settings() {
    let repo = Repo::new("hs-config");
    repo.write("old.ts", &padded("o", &[]));
    commit_at(&repo, "c1", HS_EPOCH);
    repo.git(&["rm", "-q", "old.ts"]);
    repo.write("new1.ts", &padded("o", &[0]));
    repo.write("new2.ts", &padded("o", &[0, 1, 2, 3]));
    commit_at(&repo, "c2", HS_EPOCH + 1);
    let args = ["hotspots", "HEAD", "--days", "36500", "--limit", "100"];
    let base = repo.run(&repo.root, &args);
    assert_eq!(base.status.code(), Some(0), "{}", stderr_of(&base));
    assert_eq!(
        changes_of(&json_of(&base)),
        map(&[("new1.ts", 2), ("new2.ts", 1)])
    );

    for (k, v) in [
        ("diff.renames", "false"),
        ("diff.renameLimit", "1"),
        ("diff.external", "/nonexistent/ext-diff"),
        ("diff.ts.textconv", "/nonexistent/textconv"),
        ("diff.algorithm", "patience"),
        ("status.renames", "false"),
    ] {
        repo.git(&["config", k, v]);
    }
    repo.write(".git/info/attributes", b"*.ts diff=ts\n");
    let tuned = repo.run(&repo.root, &args);
    assert_eq!(tuned.stdout, base.stdout);
    assert_eq!(tuned.stderr, base.stderr);
}

#[test]
fn hotspots_rename_similarity_ignores_diff_driver_classification() {
    let repo = Repo::new("hs-driver");
    let crlf = String::from_utf8(padded("o", &[]))
        .unwrap()
        .replace('\n', "\r\n");
    repo.write("old.ts", crlf.as_bytes());
    commit_at(&repo, "c1", HS_EPOCH);
    repo.git(&["mv", "old.ts", "new.ts"]);
    repo.write("new.ts", &padded("o", &[]));
    commit_at(&repo, "c2", HS_EPOCH + 1);
    let args = ["hotspots", "HEAD", "--days", "36500", "--limit", "100"];
    let base = repo.run(&repo.root, &args);
    assert_eq!(base.status.code(), Some(0), "{}", stderr_of(&base));
    assert_eq!(changes_of(&json_of(&base)), map(&[("new.ts", 2)]));

    repo.write(".git/info/attributes", b"*.ts diff=typescript\n");
    repo.git(&["config", "diff.typescript.binary", "true"]);
    let tuned = repo.run(&repo.root, &args);
    assert_eq!(tuned.stdout, base.stdout);
    assert_eq!(tuned.stderr, base.stderr);
}

/// Функція `k` з двома віддаленими правками: перша й остання гілки зливаються без конфлікту.
fn hs_gap(first: u32, last: u32) -> Vec<u8> {
    format!(
        "export function k(a: boolean, b: boolean) {{\n  if (a) {{ if (b) {{ return {first}; }} }}\n  // gap\n  // gap\n  // gap\n  return {last};\n}}\n"
    )
    .into_bytes()
}

#[test]
fn hotspots_rename_through_merge_counts_shared_ancestor_once() {
    let repo = Repo::new("hs-merge");
    repo.write("f.ts", &padded("f", &[]));
    repo.write("k.ts", &hs_gap(1, 0));
    commit_at(&repo, "c0", HS_EPOCH);
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("f.ts", &padded("f", &[2]));
    repo.write("k.ts", &hs_gap(2, 0));
    commit_at(&repo, "s1", HS_EPOCH + 1);
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["mv", "f.ts", "g.ts"]);
    repo.write("k.ts", &hs_gap(1, 5));
    commit_at(&repo, "rename", HS_EPOCH + 2);
    repo.git(&["merge", "-q", "--no-ff", "-m", "merge", "side"]);
    assert_eq!(
        repo.git(&["show", "HEAD:g.ts"]).as_bytes(),
        {
            let mut want = String::from_utf8(padded("f", &[2])).unwrap();
            while want.ends_with('\n') {
                want.pop();
            }
            want
        }
        .as_bytes()
    );
    let out = repo.run(&repo.root, &["hotspots", "HEAD", "--days", "36500"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    let v = json_of(&out);
    // c0 і s1 дають зміни g.ts; чисте перейменування й саме злиття — нуль; c0 досяжний двома гілками.
    // k.ts змінюють усі три нетривіальні коміти.
    assert_eq!(changes_of(&v), map(&[("g.ts", 2), ("k.ts", 3)]));
    assert_eq!(v["window"]["commits"], 3);

    // Функція `k`: створення, правка на кожній гілці — 3, спільне створення один раз;
    // `h` лише створено (правка коментаря й перейменування файла не змінюють функції).
    let fout = repo.run(
        &repo.root,
        &[
            "hotspots",
            "HEAD",
            "--days",
            "36500",
            "--changes-level",
            "function",
        ],
    );
    assert_eq!(fout.status.code(), Some(0), "{}", stderr_of(&fout));
    let fv = json_of(&fout);
    assert_eq!(changes_of(&fv), map(&[("g.ts", 1), ("k.ts", 3)]));
    assert_eq!(fv["window"], v["window"]);
    assert_eq!(fv["historyIssues"], serde_json::json!([]));
}

fn clone_of(source: &Repo, name: &str, extra: &[&str]) -> PathBuf {
    let clone = source.home.join(name);
    let mut cmd = Command::new("git");
    cmd.args(["clone", "-q"])
        .args(extra)
        .arg(file_url(&source.root))
        .arg(&clone);
    isolate(&mut cmd, &source.home);
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    clone
}

fn is_missing(repo_dir: &Path, home: &Path, oid: &str) -> bool {
    let mut cmd = Command::new("git");
    cmd.args(["rev-list", "--objects", "--missing=print", "HEAD"])
        .current_dir(repo_dir)
        .env("GIT_NO_LAZY_FETCH", "1");
    isolate(&mut cmd, home);
    let listing = String::from_utf8(cmd.output().unwrap().stdout).unwrap();
    listing.lines().any(|l| l == format!("?{oid}"))
}

#[test]
fn hotspots_shallow_clone_is_fatal_even_without_candidates() {
    for (name, body) in [
        ("hs-shallow-full", HS_COMPLEX),
        ("hs-shallow-empty", "export function f() { return 1; }\n"),
    ] {
        let source = Repo::new(name);
        source.write("a.ts", body.as_bytes());
        commit_at(&source, "one", HS_EPOCH);
        source.write("b.ts", body.as_bytes());
        commit_at(&source, "two", HS_EPOCH + 1);
        let clone = clone_of(&source, "shallow", &["--depth", "1"]);
        let full = clone_of(&source, "full", &[]);
        for args in [
            &["hotspots", "HEAD"][..],
            &["hotspots", "HEAD", "--changes-level", "function"][..],
        ] {
            assert_fatal(&source.run(&clone, args));
            assert_eq!(source.run(&full, args).status.code(), Some(0));
        }
    }
}

#[test]
fn hotspots_missing_history_objects_are_fatal() {
    let remove = |repo: &Repo, spec: &str| {
        let oid = repo.git(&["rev-parse", spec]);
        let obj = repo.loose_object(&oid);
        make_writable(&obj);
        fs::remove_file(obj).unwrap();
    };
    let modes: [&[&str]; 2] = [
        &["hotspots", "HEAD"],
        &["hotspots", "HEAD", "--changes-level", "function"],
    ];
    // (назва, що знищити, чи без кандидатів); дерева без кандидатів не порівнюються.
    for (name, victim, trivial) in [
        ("hs-miss-commit", "HEAD~1", false),
        ("hs-miss-commit-empty", "HEAD~1", true),
        ("hs-miss-tree", "HEAD~1^{tree}", false),
    ] {
        let repo = Repo::new(name);
        for n in 0..3 {
            let body = if trivial {
                format!("// {n}\nexport function f() {{ return 1; }}\n").into_bytes()
            } else {
                hs_ver(&n.to_string())
            };
            repo.write("a.ts", &body);
            commit_at(&repo, "c", HS_EPOCH + n);
        }
        for args in modes {
            assert_eq!(repo.run(&repo.root, args).status.code(), Some(0));
        }
        remove(&repo, victim);
        for args in modes {
            assert_fatal(&repo.run(&repo.root, args));
        }
    }

    // Blob старого імені потрібний для порівняння неточного перейменування.
    let repo = Repo::new("hs-miss-blob");
    repo.write("old.ts", &padded("o", &[]));
    commit_at(&repo, "c1", HS_EPOCH);
    repo.git(&["rm", "-q", "old.ts"]);
    repo.write("new.ts", &padded("o", &[1]));
    commit_at(&repo, "c2", HS_EPOCH + 1);
    for args in modes {
        assert_eq!(repo.run(&repo.root, args).status.code(), Some(0));
    }
    destroy_blob(&repo, "old.ts", "HEAD~1");
    for args in modes {
        assert_fatal(&repo.run(&repo.root, args));
    }
}

/// Часткова діагностика однієї гілки не знімає перевірки потрібних об'єктів іншої гілки.
#[test]
fn hotspots_fatal_history_failure_wins_over_an_issue_on_a_sibling_branch() {
    let text = |ret: u32| {
        format!("export function f(a: boolean, b: boolean) {{ if (a) {{ if (b) {{ return {ret}; }} }} return 0; }}\n")
            .into_bytes()
    };
    let repo = Repo::new("hs-fatal-sibling");
    repo.write("app.ts", &text(1));
    commit_at(&repo, "base", HS_EPOCH);
    repo.git(&["checkout", "-q", "-b", "bad"]);
    repo.write("app.ts", b"export function f(");
    commit_at(&repo, "bad", HS_EPOCH + 2);
    repo.git(&["checkout", "-q", "main"]);
    repo.write("app.ts", &text(2));
    commit_at(&repo, "good", HS_EPOCH + 1);
    // Результат злиття бере справний файл.
    repo.git(&["merge", "-q", "--no-ff", "-s", "ours", "-m", "merge", "bad"]);
    let args: &[&str] = &[
        "hotspots",
        "HEAD",
        "--days",
        "36500",
        "--changes-level",
        "function",
    ];
    assert_eq!(repo.run(&repo.root, args).status.code(), Some(1));
    destroy_blob(&repo, "app.ts", "HEAD^^");
    assert_fatal(&repo.run(&repo.root, args));
}

/// Правка за тим самим шляхом: файловому рівню старий blob не потрібен, а функційному потрібен
/// для порівняння записів, тож його відсутність — фатальна відмова, а не нуль змін.
#[test]
fn hotspots_function_level_needs_historical_blob_of_same_path_edit() {
    let repo = Repo::new("hs-fn-miss-blob");
    repo.write("a.ts", &hs_fn_text(1));
    commit_at(&repo, "c1", HS_EPOCH);
    repo.write("a.ts", &hs_fn_text(2));
    commit_at(&repo, "c2", HS_EPOCH + 1);
    let file = ["hotspots", "HEAD"];
    let func = ["hotspots", "HEAD", "--changes-level", "function"];
    assert_eq!(
        changes_of(&json_of(&repo.run(&repo.root, &func))),
        map(&[("a.ts", 2)])
    );
    destroy_blob(&repo, "a.ts", "HEAD~1");
    assert_eq!(repo.run(&repo.root, &file).status.code(), Some(0));
    assert_fatal(&repo.run(&repo.root, &func));
}

#[test]
fn hotspots_partial_clone_keeps_missing_objects_missing() {
    let source = Repo::new("hs-partial-src");
    source.write("old.ts", &padded("o", &[]));
    source.write("other.ts", &padded("x", &[]));
    commit_at(&source, "c1", HS_EPOCH);
    source.git(&["rm", "-q", "old.ts"]);
    source.write("new.ts", &padded("o", &[1]));
    commit_at(&source, "c2", HS_EPOCH + 1);
    source.git(&["config", "uploadpack.allowFilter", "true"]);
    let old = source.git(&["rev-parse", "HEAD~1:old.ts"]);
    let other = source.git(&["rev-parse", "HEAD:other.ts"]);
    let new = source.git(&["rev-parse", "HEAD:new.ts"]);
    let partial = ["--filter=blob:none", "--no-checkout"];

    // Blob потрібен лише аналізу: пофайлова помилка й код 1, без довантаження.
    let clone = clone_of(&source, "partial-analysis", &partial);
    let out = source.run(&clone, &["hotspots", "HEAD"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["unparsed"].as_array().unwrap().len(), 2);
    assert_eq!(v["unparsed"][0]["error"], "read-error");
    assert!(is_missing(&clone, &source.home, &new));

    // new.ts прочитаний, other.ts — ні, а старий blob бракує порівнянню: код 2 переважає.
    let clone = clone_of(&source, "partial-compare", &partial);
    let mut cmd = Command::new("git");
    cmd.args(["hash-object", "-w", "--stdin"])
        .current_dir(&clone)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null());
    isolate(&mut cmd, &source.home);
    let mut child = cmd.spawn().unwrap();
    {
        use std::io::Write;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&padded("o", &[1]))
            .unwrap();
    }
    assert!(child.wait().unwrap().success());
    assert!(is_missing(&clone, &source.home, &old));
    assert!(is_missing(&clone, &source.home, &other));
    assert_fatal(&source.run(&clone, &["hotspots", "HEAD"]));
    assert!(is_missing(&clone, &source.home, &old));
    assert!(is_missing(&clone, &source.home, &other));
}

#[cfg(unix)]
#[test]
fn hotspots_skipped_rename_search_is_fatal_despite_git_success() {
    use std::os::unix::fs::OpenOptionsExt;
    let repo = Repo::new("hs-skipped");
    repo.write("old.ts", &padded("o", &[]));
    commit_at(&repo, "c1", HS_EPOCH);
    repo.git(&["rm", "-q", "old.ts"]);
    repo.write("new1.ts", &padded("o", &[0]));
    repo.write("new2.ts", &padded("o", &[0, 1, 2, 3]));
    commit_at(&repo, "c2", HS_EPOCH + 1);
    for args in [
        &["hotspots", "HEAD"][..],
        &["hotspots", "HEAD", "--changes-level", "function"][..],
    ] {
        let control = repo.run(&repo.root, args);
        assert_eq!(control.status.code(), Some(0), "{}", stderr_of(&control));
    }

    // Обгортка підміняє `-l0` на `-l1`: пошук неточних перейменувань із двома кандидатами пропускається.
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join("git"))
        .find(|p| p.is_file())
        .unwrap();
    let bin = repo.home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let script = format!(
        "#!/bin/sh\nn=$#\nwhile [ \"$n\" -gt 0 ]; do\n  a=$1; shift\n  [ \"$a\" = \"-l0\" ] && a=-l1\n  set -- \"$@\" \"$a\"\n  n=$((n-1))\ndone\nexec '{}' \"$@\"\n",
        real.display()
    );
    {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o755)
            .open(bin.join("git"))
            .unwrap();
        f.write_all(script.as_bytes()).unwrap();
        f.sync_all().unwrap();
    }
    let path = std::env::join_paths(
        std::iter::once(bin.clone())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();

    // Фікстура: Git справді повідомляє про пропущений пошук, але завершується зі статусом 0.
    let mut cmd = Command::new(bin.join("git"));
    cmd.args(["diff", "--raw", "-M50%", "-l0", "HEAD~1", "HEAD"])
        .current_dir(&repo.root);
    isolate(&mut cmd, &repo.home);
    let probe = cmd.output().unwrap();
    assert!(probe.status.success());
    assert!(
        !probe.stderr.is_empty(),
        "обгортка не примусила пропуск пошуку"
    );

    for args in [
        &["hotspots", "HEAD"][..],
        &["hotspots", "HEAD", "--changes-level", "function"][..],
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_osavul"));
        cmd.args(args).current_dir(&repo.root).env("PATH", &path);
        isolate(&mut cmd, &repo.home);
        assert_fatal(&cmd.output().unwrap());
    }
}

/// Рівень `function`: усі опубліковані поля збігаються із записом `functions` на тому самому SHA,
/// `score` дорівнює точному добутку, а кожна складна функція входить до рейтингу.
fn hs_function_level(repo: &Repo, rev: &str) -> serde_json::Value {
    let out = repo.run(
        &repo.root,
        &[
            "hotspots",
            rev,
            "--changes-level",
            "function",
            "--days",
            "36500",
            "--limit",
            "1000",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{rev}: {}", stderr_of(&out));
    let v = json_of(&out);
    assert_eq!(v["historyIssues"], serde_json::json!([]), "{rev}");
    let funcs = json_of(&repo.run(&repo.root, &["functions", rev]));
    let at = |r: &serde_json::Value| {
        (
            r["nameAt"]["line"].as_u64().unwrap(),
            r["nameAt"]["col"].as_u64().unwrap(),
        )
    };
    let mut published = std::collections::BTreeMap::new();
    let mut complex = 0;
    for file in funcs["files"].as_array().unwrap() {
        let path = file["path"].as_str().unwrap().to_string();
        for r in file["functions"].as_array().unwrap() {
            complex += usize::from(r["cognitive"].as_u64().unwrap() > 0);
            published.insert((path.clone(), at(r)), r.clone());
        }
    }
    let hot = v["hotspots"].as_array().unwrap();
    assert_eq!(hot.len(), complex, "{rev}");
    assert_eq!(v["ranked"], complex, "{rev}");
    for h in hot {
        let r = &published[&(h["path"].as_str().unwrap().to_string(), at(h))];
        for key in [
            "name",
            "nameAt",
            "start",
            "body",
            "cyclomatic",
            "cognitive",
            "nesting",
            "lines",
            "params",
        ] {
            assert_eq!(h[key], r[key], "{rev}: {key}");
        }
        assert_eq!(
            h["score"].as_u64().unwrap(),
            h["cognitive"].as_u64().unwrap() * h["changes"].as_u64().unwrap()
        );
    }
    v
}

/// `changes` усіх записів із цим шляхом та іменем у порядку рядків `nameAt`.
fn fn_changes(v: &serde_json::Value, path: &str, name: &str) -> Vec<u64> {
    let mut rows: Vec<(u64, u64)> = v["hotspots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["path"] == path && h["name"] == name)
        .map(|h| {
            (
                h["nameAt"]["line"].as_u64().unwrap(),
                h["changes"].as_u64().unwrap(),
            )
        })
        .collect();
    rows.sort();
    rows.into_iter().map(|(_, c)| c).collect()
}

/// Однакові за змістом приклади для Rust і TypeScript; кожна функція має cognitive 3.
#[derive(Clone, Copy)]
struct Lang {
    ts: bool,
}

impl Lang {
    fn ext(self) -> &'static str {
        if self.ts { "ts" } else { "rs" }
    }

    fn nest(self, ret: u32) -> String {
        if self.ts {
            format!("if (a) {{ if (b) {{ return {ret}; }} }}")
        } else {
            format!("if a {{ if b {{ return {ret}; }} }}")
        }
    }

    fn func(self, ind: &str, member: bool, name: &str, stmts: &[String]) -> String {
        let (head, tail) = match (self.ts, member) {
            (true, false) => (
                format!("export function {name}(a: boolean, b: boolean) {{"),
                "return 0;",
            ),
            (true, true) => (format!("{name}(a: boolean, b: boolean) {{"), "return 0;"),
            (false, _) => (format!("pub fn {name}(a: bool, b: bool) -> u32 {{"), "0"),
        };
        let mut s = format!("{ind}{head}\n");
        for line in stmts {
            s += &format!("{ind}  {line}\n");
        }
        s + &format!("{ind}  {tail}\n{ind}}}\n")
    }

    fn free(self, name: &str, ret: u32) -> String {
        self.func("", false, name, &[self.nest(ret)])
    }

    fn method(self, name: &str, ret: u32) -> String {
        self.func("  ", true, name, &[self.nest(ret)])
    }

    fn container(self, name: &str, members: &[String]) -> String {
        let head = if self.ts {
            format!("export class {name} {{\n")
        } else {
            format!("pub struct {name};\nimpl {name} {{\n")
        };
        head + &members.concat() + "}\n"
    }

    /// Вкладена функція `inner` у вигляді рядків без відступу власника.
    fn inner(self, ret: u32, comment: bool, param: &str) -> Vec<String> {
        let (head, cond, tail) = if self.ts {
            (
                format!("function inner({param}: boolean, d: boolean) {{"),
                format!("if ({param}) {{ if (d) {{ return {ret}; }} }}"),
                "return 0;",
            )
        } else {
            (
                format!("fn inner({param}: bool, d: bool) -> u32 {{"),
                format!("if {param} {{ if d {{ return {ret}; }} }}"),
                "0",
            )
        };
        let mut lines = vec![head];
        if comment {
            lines.push("  // note".to_string());
        }
        lines.push(format!("  {cond}"));
        lines.push(format!("  {tail}"));
        lines.push("}".to_string());
        lines
    }
}

fn commit_step(repo: &Repo, t: &mut i64, msg: &str) -> String {
    *t += 1;
    commit_at(repo, msg, HS_EPOCH + *t)
}

/// Кілька правок першої з двох сусідніх функцій одним комітом і вставлення над обома.
#[test]
fn hotspots_function_counts_adjacent_edits_and_inserted_lines() {
    for l in [Lang { ts: true }, Lang { ts: false }] {
        let repo = Repo::new(&format!("hs-fn-adj-{}", l.ext()));
        let path = format!("a.{}", l.ext());
        let text = |v: u32, pad: bool| {
            let first = l.func(
                "",
                false,
                "first",
                &[format!("// head {v}"), l.nest(v), format!("// tail {v}")],
            );
            let pad = if pad { "// pad\n// pad\n// pad\n" } else { "" };
            format!("{pad}{first}{}", l.free("second", 1)).into_bytes()
        };
        let mut t = 0;
        repo.write(&path, &text(1, false));
        let c1 = commit_step(&repo, &mut t, "create");
        repo.write(&path, &text(2, false));
        let c2 = commit_step(&repo, &mut t, "edit first");
        repo.write(&path, &text(2, true));
        let c3 = commit_step(&repo, &mut t, "insert above");
        for (sha, first) in [(c1, 1), (c2, 2), (c3, 2)] {
            let v = hs_function_level(&repo, &sha);
            assert_eq!(fn_changes(&v, &path, "first"), [first], "{sha}");
            assert_eq!(fn_changes(&v, &path, "second"), [1], "{sha}");
        }
    }
}

#[test]
fn hotspots_function_counts_same_name_methods_reorder_and_renames() {
    for l in [Lang { ts: true }, Lang { ts: false }] {
        let repo = Repo::new(&format!("hs-fn-methods-{}", l.ext()));
        let ext = l.ext();
        let text = |ra: u32, swapped: bool, other: &str, rb: u32| {
            let run = l.method("run", ra);
            let other = l.method(other, 2);
            let a = if swapped { [other, run] } else { [run, other] };
            let b = l.method("run", rb);
            format!("{}{}", l.container("A", &a), l.container("B", &[b])).into_bytes()
        };
        let mut t = 0;
        repo.write(&format!("m.{ext}"), &text(1, false, "other", 3));
        let c1 = commit_step(&repo, &mut t, "create");
        repo.write(&format!("m.{ext}"), &text(9, false, "other", 3));
        let c2 = commit_step(&repo, &mut t, "edit A.run");
        repo.write(&format!("m.{ext}"), &text(9, true, "other", 3));
        let c3 = commit_step(&repo, &mut t, "reorder");
        repo.git(&["mv", &format!("m.{ext}"), &format!("n.{ext}")]);
        let c4 = commit_step(&repo, &mut t, "pure file rename");
        repo.write(&format!("n.{ext}"), &text(9, true, "renamed", 3));
        let c5 = commit_step(&repo, &mut t, "rename method");
        repo.git(&["mv", &format!("n.{ext}"), &format!("p.{ext}")]);
        repo.write(&format!("p.{ext}"), &text(9, true, "renamed", 4));
        let c6 = commit_step(&repo, &mut t, "rename file and edit B.run");

        let expect = |sha: &str, path: &str, run: [u64; 2], other: &str, n: u64| {
            let v = hs_function_level(&repo, sha);
            assert_eq!(fn_changes(&v, path, "run"), run, "{sha}");
            assert_eq!(fn_changes(&v, path, other), [n], "{sha}");
        };
        expect(&c1, &format!("m.{ext}"), [1, 1], "other", 1);
        expect(&c2, &format!("m.{ext}"), [2, 1], "other", 1);
        expect(&c3, &format!("m.{ext}"), [2, 1], "other", 1);
        expect(&c4, &format!("n.{ext}"), [2, 1], "other", 1);
        expect(&c5, &format!("n.{ext}"), [2, 1], "renamed", 2);
        expect(&c6, &format!("p.{ext}"), [2, 2], "renamed", 2);
    }
}

#[test]
fn hotspots_function_counts_creation_nesting_and_text_edits() {
    for l in [Lang { ts: true }, Lang { ts: false }] {
        let repo = Repo::new(&format!("hs-fn-nest-{}", l.ext()));
        let ext = l.ext();
        let (old, again, nest) = (
            format!("old.{ext}"),
            format!("again.{ext}"),
            format!("n.{ext}"),
        );
        let mut t = 0;
        repo.write(&old, l.free("early", 1).as_bytes());
        repo.write(&again, l.free("again", 1).as_bytes());
        commit_step(&repo, &mut t, "create old and again");
        repo.write(&old, (l.free("early", 1) + &l.free("late", 1)).as_bytes());
        commit_step(&repo, &mut t, "late creation in old file");
        repo.git(&["rm", "-q", &again]);
        commit_step(&repo, &mut t, "delete");
        repo.write(&again, l.free("again", 2).as_bytes());
        let c4 = commit_step(&repo, &mut t, "recreate");
        let v = hs_function_level(&repo, &c4);
        assert_eq!(fn_changes(&v, &old, "early"), [1]);
        assert_eq!(fn_changes(&v, &old, "late"), [1]);
        assert_eq!(fn_changes(&v, &again, "again"), [1]);

        let text = |with: bool, ret: u32, comment: bool, param: &str, wide: bool| {
            let mut stmts = vec![];
            if with {
                stmts.extend(l.inner(ret, comment, param));
            }
            let nest = l.nest(1);
            stmts.push(if wide {
                nest.replacen("if ", "if  ", 1)
            } else {
                nest
            });
            l.func("", false, "outer", &stmts).into_bytes()
        };
        let steps = [
            (text(true, 1, false, "c", false), (1, Some(1))),
            (text(true, 2, false, "c", false), (1, Some(2))),
            (text(true, 2, true, "c", false), (1, Some(3))),
            (text(true, 2, true, "c", true), (2, Some(3))),
            (text(true, 2, true, "e", true), (2, Some(4))),
            (text(false, 2, true, "e", true), (3, None)),
            (text(true, 2, true, "e", true), (4, Some(1))),
        ];
        for (i, (content, (outer, inner))) in steps.into_iter().enumerate() {
            repo.write(&nest, &content);
            let sha = commit_step(&repo, &mut t, &format!("nest step {i}"));
            let v = hs_function_level(&repo, &sha);
            assert_eq!(fn_changes(&v, &nest, "outer"), [outer], "step {i}");
            let expected: Vec<u64> = inner.into_iter().collect();
            assert_eq!(fn_changes(&v, &nest, "inner"), expected, "step {i}");
        }
    }
}

/// Поділ і об'єднання зі збереженим ключем: чужі правки не переходять до результату.
#[test]
fn hotspots_function_counts_split_and_merge_with_preserved_key() {
    for l in [Lang { ts: true }, Lang { ts: false }] {
        let repo = Repo::new(&format!("hs-fn-split-{}", l.ext()));
        let ext = l.ext();
        let (s, m) = (format!("s.{ext}"), format!("m.{ext}"));
        let whole = l.func("", false, "f", &[l.nest(1), l.nest(2)]);
        let mut t = 0;
        repo.write(&s, whole.as_bytes());
        repo.write(&m, (l.free("p", 1) + &l.free("q", 1)).as_bytes());
        commit_step(&repo, &mut t, "create");
        let split = l.func("", false, "f", &[l.nest(1), "g(a, b);".to_string()]) + &l.free("g", 2);
        repo.write(&s, split.as_bytes());
        let c2 = commit_step(&repo, &mut t, "split f");
        repo.write(&m, (l.free("p", 2) + &l.free("q", 1)).as_bytes());
        commit_step(&repo, &mut t, "edit p");
        repo.write(&m, (l.free("p", 2) + &l.free("q", 2)).as_bytes());
        let c4 = commit_step(&repo, &mut t, "edit q");
        let merged = l.func(
            "",
            false,
            "p",
            &[l.nest(2), l.nest(2).replace("return 2", "return 3")],
        );
        repo.write(&m, merged.as_bytes());
        let c5 = commit_step(&repo, &mut t, "merge q into p");

        let v = hs_function_level(&repo, &c2);
        assert_eq!(fn_changes(&v, &s, "f"), [2]);
        assert_eq!(fn_changes(&v, &s, "g"), [1]);
        assert_eq!(fn_changes(&v, &m, "p"), [1]);
        assert_eq!(fn_changes(&v, &m, "q"), [1]);
        let v = hs_function_level(&repo, &c4);
        assert_eq!(fn_changes(&v, &m, "p"), [2]);
        assert_eq!(fn_changes(&v, &m, "q"), [2]);
        let v = hs_function_level(&repo, &c5);
        assert_eq!(fn_changes(&v, &m, "p"), [3]);
        assert!(fn_changes(&v, &m, "q").is_empty());
        assert_eq!(fn_changes(&v, &s, "f"), [2]);
        assert_eq!(fn_changes(&v, &s, "g"), [1]);
    }
}

fn fn_args(days: &str) -> [&str; 6] {
    [
        "hotspots",
        "HEAD",
        "--changes-level",
        "function",
        "--days",
        days,
    ]
}

/// Колізія імені в одній області лишає без підрахунку обидві цілі, а незалежна функція
/// того самого файла має точне число; діагностики адресують ціль і ребро.
#[test]
fn hotspots_function_level_collision_excludes_targets_but_not_neighbours() {
    let repo = Repo::new("hs-fn-collision");
    let text = |a: u32, b: u32, solo: u32| {
        let f = |name: &str, n: u32| {
            format!(
                "pub fn {name}(a: bool, b: bool) -> u32 {{ if a {{ if b {{ return {n}; }} }} 0 }}\n"
            )
        };
        format!("{}{}{}", f("dup", a), f("dup", b), f("solo", solo)).into_bytes()
    };
    repo.write("lib.rs", &text(1, 2, 1));
    let parent = commit_at(&repo, "c1", HS_EPOCH);
    repo.write("lib.rs", &text(3, 4, 9));
    let child = commit_at(&repo, "c2", HS_EPOCH + 1);

    let args = fn_args("36500");
    let out = repo.run(&repo.root, &args);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert!(out.stderr.is_empty());
    let v = json_of(&out);
    assert_eq!(v["complete"], false);
    assert_eq!(v["unparsed"], serde_json::json!([]));
    assert_eq!(v["ranked"], 1);
    let hot = v["hotspots"].as_array().unwrap();
    assert_eq!(hot.len(), 1);
    assert_eq!(hot[0]["name"], "solo");
    assert_eq!(hot[0]["changes"], 2);
    assert_eq!(
        hot[0]["score"].as_u64().unwrap(),
        2 * hot[0]["cognitive"].as_u64().unwrap()
    );

    let funcs = json_of(&repo.run(&repo.root, &["functions", "HEAD"]));
    let dups: Vec<&serde_json::Value> = funcs["files"][0]["functions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["name"] == "dup")
        .collect();
    assert_eq!(dups.len(), 2);
    let issues = v["historyIssues"].as_array().unwrap();
    assert_eq!(issues.len(), 2);
    for (issue, dup) in issues.iter().zip(dups) {
        assert_eq!(issue["path"], "lib.rs");
        assert_eq!(issue["nameAt"], dup["nameAt"]);
        assert_eq!(issue["start"], dup["start"]);
        assert_eq!(issue["child"], child);
        assert_eq!(issue["parent"], parent);
        assert_eq!(issue["historicalPath"], "lib.rs");
        assert_eq!(issue["reason"], "ambiguous-match");
    }
    let limited = json_of(&repo.run(&repo.root, &[&args[..], &["--limit", "1"]].concat()));
    assert_eq!(limited["historyIssues"], v["historyIssues"]);
}

/// Нерозібраний потрібний предок виключає ціль; давній нерозібраний код, який жодне потрібне
/// ребро не читає, повноту не псує.
#[test]
fn hotspots_function_level_unparsed_ancestor_matters_only_on_needed_edges() {
    let repo = Repo::new("hs-fn-unparsed");
    let k = |n: u32| {
        format!(
            "export function {}(a: boolean, b: boolean) {{ if (a) {{ if (b) {{ return {n}; }} }} return 0; }}\n",
            "k"
        )
    };
    repo.write("u.ts", k(1).as_bytes());
    repo.write("solo.ts", k(1).as_bytes());
    commit_at(&repo, "c1", HS_EPOCH);
    repo.write("u.ts", b"export function k(a: boolean {\n");
    repo.write("solo.ts", k(2).as_bytes());
    let broken = commit_at(&repo, "c2", HS_EPOCH + 1);
    repo.write("u.ts", k(3).as_bytes());
    repo.write("solo.ts", k(3).as_bytes());
    let tip = commit_at(&repo, "c3", HS_EPOCH + 2);

    let out = repo.run(&repo.root, &fn_args("36500"));
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let v = json_of(&out);
    assert_eq!(v["unparsed"], serde_json::json!([]));
    assert_eq!(changes_of(&v), map(&[("solo.ts", 3)]));
    let issues = v["historyIssues"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["path"], "u.ts");
    assert_eq!(issues[0]["child"], tip);
    assert_eq!(issues[0]["parent"], broken);
    assert_eq!(issues[0]["historicalPath"], "u.ts");
    assert_eq!(issues[0]["reason"], "syntax-error");

    // Давній нерозібраний корінь поза вікном: ребро c2 -> корінь не потрібне.
    let repo = Repo::new("hs-fn-old-broken");
    let t = |d: i64| HS_EPOCH + d * HS_DAY;
    repo.write("old.ts", b"export function k(a: boolean {\n");
    let root = commit_at(&repo, "root", t(0));
    repo.write("old.ts", k(1).as_bytes());
    let fixed = commit_at(&repo, "fixed", t(1));
    repo.write("old.ts", k(2).as_bytes());
    commit_at(&repo, "tip", t(100));
    let out = repo.run(&repo.root, &fn_args("10"));
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    let v = json_of(&out);
    assert_eq!(v["historyIssues"], serde_json::json!([]));
    assert_eq!(changes_of(&v), map(&[("old.ts", 1)]));
    // З вікном, що охоплює корінь, те саме ребро потрібне.
    let out = repo.run(&repo.root, &fn_args("36500"));
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let v = json_of(&out);
    assert_eq!(v["hotspots"], serde_json::json!([]));
    let issues = v["historyIssues"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["child"], fixed);
    assert_eq!(issues[0]["parent"], root);
    assert_eq!(issues[0]["reason"], "syntax-error");
}

/// Перейменування між режимами парсера читає кожну версію за її шляхом; сирі байти обох
/// шляхів у діагностиці відповідають цілі та проблемній історичній версії.
#[test]
fn hotspots_function_level_rename_reads_versions_by_own_path_and_raw_names() {
    let pad: String = (0..30).map(|i| format!("// pad line {i}\n")).collect();
    let f = |n: u32| {
        format!(
            "export function f(a: boolean, b: boolean) {{ if (a) {{ if (b) {{ return {n}; }} }} return 0; }}\n"
        )
    };
    let repo = Repo::new("hs-fn-mode-rename");
    // `<number>y` допустимо лише в `.ts`; у `.tsx` це був би початок JSX-елемента.
    repo.write(
        "m.ts",
        format!("{pad}{}export const x = <number>y;\n", f(1)).as_bytes(),
    );
    commit_at(&repo, "c1", HS_EPOCH);
    repo.git(&["mv", "m.ts", "m.tsx"]);
    repo.write(
        "m.tsx",
        format!("{pad}{}export const x = y as number;\n", f(2)).as_bytes(),
    );
    commit_at(&repo, "c2", HS_EPOCH + 1);
    let out = repo.run(&repo.root, &fn_args("36500"));
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    let v = json_of(&out);
    assert_eq!(v["historyIssues"], serde_json::json!([]));
    assert_eq!(changes_of(&v), map(&[("m.tsx", 2)]));

    // Сирі шляхи: попередня версія має синтаксичну помилку й інше ім'я файла.
    let repo = Repo::new("hs-fn-raw-rename");
    let put = |content: &[u8], path: &[u8]| {
        let blob = repo.git_stdin(&["hash-object", "-w", "--stdin"], content);
        let info = [
            format!("100644 {blob}\t").into_bytes(),
            path.to_vec(),
            b"\n".to_vec(),
        ]
        .concat();
        repo.git_stdin(&["update-index", "--add", "--index-info"], &info);
    };
    let drop = |path: &[u8]| {
        let info = [
            b"0 0000000000000000000000000000000000000000\t".to_vec(),
            path.to_vec(),
            b"\n".to_vec(),
        ]
        .concat();
        repo.git_stdin(&["update-index", "--index-info"], &info);
    };
    let good = padded("o", &[]);
    put(&[good.clone(), b"}\n".to_vec()].concat(), b"o\xffld.ts");
    repo.git(&["commit", "-q", "-m", "one"]);
    let parent = repo.git(&["rev-parse", "HEAD"]);
    drop(b"o\xffld.ts");
    put(&good, b"n\xffew.ts");
    repo.git(&["commit", "-q", "-m", "two"]);
    let child = repo.git(&["rev-parse", "HEAD"]);
    let out = repo.run(&repo.root, &fn_args("36500"));
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    let v = json_of(&out);
    assert_eq!(v["hotspots"], serde_json::json!([]));
    let issues = v["historyIssues"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    let issue = &issues[0];
    assert!(issue["path"].is_null() && issue["historicalPath"].is_null());
    assert_eq!(issue["pathBytes"], "6eff65772e7473");
    assert_eq!(issue["historicalPathBytes"], "6fff6c642e7473");
    assert_eq!(issue["child"], child);
    assert_eq!(issue["parent"], parent);
    assert_eq!(issue["reason"], "syntax-error");
}

// Виявляє втрату або зсув `scope.skipped` в будь-якому з п'яти звітів коміту: два `.py` і один
// `.go` дають однакові кількості, тестовий префікс виключає лише пропуски покриття, а порядок
// ключів і порожній `generated` стабільні між запусками.
#[test]
fn all_commit_reports_publish_skipped_counts() {
    let repo = Repo::new("skipped-all");
    repo.write("a.ts", b"export function f() { return 1; }\n");
    repo.write("b.py", b"x = 1\n");
    repo.write("sub/c.py", b"y = 2\n");
    repo.write("t/d.py", b"z = 3\n");
    repo.write("e.go", b"package e\n");
    repo.commit("one");
    let lcov = repo.home.join("skipped.info");
    fs::write(&lcov, "SF:a.ts\nDA:1,1\nend_of_record\n").unwrap();
    let lcov = lcov.to_str().unwrap().to_string();
    let full = serde_json::json!({"unsupported": {".go": 1, ".py": 3}, "generated": {}});
    let tested = serde_json::json!({"unsupported": {".go": 1, ".py": 2}, "generated": {}});
    let cases: Vec<(Vec<&str>, serde_json::Value)> = vec![
        (vec!["complexity", "HEAD"], full.clone()),
        (vec!["complexity", "HEAD", "--metric", "loc"], full.clone()),
        (
            vec!["complexity", "HEAD", "--metric", "cognitive"],
            full.clone(),
        ),
        (vec!["functions", "HEAD"], full.clone()),
        (vec!["duplication", "HEAD"], full.clone()),
        (vec!["hotspots", "HEAD"], full.clone()),
        (
            vec!["hotspots", "HEAD", "--changes-level", "function"],
            full.clone(),
        ),
        (vec!["coverage", "HEAD", "--lcov", &lcov], full.clone()),
        (
            vec!["coverage", "HEAD", "--lcov", &lcov, "--tests", "t"],
            tested,
        ),
    ];
    for (args, want) in cases {
        let first = repo.run(&repo.root, &args);
        let again = repo.run(&repo.root, &args);
        assert_eq!(first.status.code(), Some(0), "{args:?}");
        assert_eq!(first.stdout, again.stdout, "{args:?}");
        let v = json_of(&first);
        assert_eq!(v["scope"]["skipped"], want, "{args:?}");
        // `Value` сортує ключі, тому порядок полів перевіряється за сирим текстом.
        let text = String::from_utf8(first.stdout.clone()).unwrap();
        let at = |key: &str| text.find(&format!("\"{key}\":")).unwrap();
        let order = [
            "scope",
            "input",
            "entries",
            "suffixes",
            "skipped",
            "unsupported",
        ];
        assert!(order.windows(2).all(|w| at(w[0]) < at(w[1])), "{args:?}");
        assert!(text.contains(",\"generated\":{}}"), "{args:?}");
    }
    let one = repo.run(&repo.root, &["functions", "HEAD", "--file", "a.ts"]);
    assert_eq!(one.status.code(), Some(0));
    assert_eq!(
        json_of(&one)["scope"]["skipped"],
        serde_json::json!({"unsupported": {}, "generated": {}})
    );
}

const UNMEASURED: &str = "gate: нічого не виміряно\n";

/// Обидві форми gate на цілі, де є лише непідтримуваний код: код 3, єдиний рядок stdout, зведення
/// в stderr. Ловить хибний успіх із нульовими сумами за відсутності будь-якого виміру.
#[test]
fn gate_target_with_only_unsupported_code_is_unmeasured_in_both_forms() {
    let repo = Repo::new("gate-unmeasured");
    repo.write("a.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    fs::remove_file(repo.root.join("a.ts")).unwrap();
    repo.write("x.py", b"print(1)\n");
    repo.write("infra/main.tf", b"resource \"a\" \"b\" {}\n");
    repo.write("notes.md", b"# notes\n");
    let rev = repo.commit("target");
    let commit = gate(&repo, &repo.root, &base, &rev);
    let path = gate_path(&repo, &repo.root, &base, ".");
    for out in [&commit, &path] {
        assert_eq!(out.status.code(), Some(3), "{}", stderr_of(out));
        assert_eq!(stdout_of(out), UNMEASURED);
        let err = stderr_of(out);
        assert!(
            err.contains("ціль: empty-test: пропущено файлів коду без підтримки: .py 1, .tf 1\n"),
            "{err}"
        );
    }
    assert_eq!(commit.stderr, path.stderr);
    let again = gate(&repo, &repo.root, &base, &rev);
    assert_eq!((again.stdout, again.stderr), (commit.stdout, commit.stderr));
}

/// Невиміряна база сама код 3 не дає, а будь-який успішний вимір цілі (чистий короткий файл,
/// файл лише для дублювання) лишає звичайне порівняння.
#[test]
fn gate_measured_targets_and_unmeasured_base_keep_the_comparison() {
    let repo = Repo::new("gate-measured");
    repo.write("x.py", b"print(1)\n");
    let base = repo.commit("base");
    repo.write("short.ts", b"let a = 1;\n");
    let short = repo.commit("short");
    fs::remove_file(repo.root.join("short.ts")).unwrap();
    repo.write("target/only_dup.ts", b"let a = 1;\n");
    let dup_only = repo.commit("dup only");
    for rev in [&short, &dup_only] {
        let commit = gate(&repo, &repo.root, &base, rev);
        assert_eq!(commit.status.code(), Some(0), "{}", stderr_of(&commit));
        assert!(stdout_of(&commit).ends_with("gate: пройдено\n"));
    }
    let path = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(path.status.code(), Some(0), "{}", stderr_of(&path));
}

#[test]
fn gate_documents_only_and_empty_targets_keep_the_comparison() {
    let repo = Repo::new("gate-docs");
    repo.write("a.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    fs::remove_file(repo.root.join("a.ts")).unwrap();
    repo.write("notes.md", b"# notes\n");
    let docs = repo.commit("docs");
    for out in [
        gate(&repo, &repo.root, &base, &docs),
        gate_path(&repo, &repo.root, &base, "."),
    ] {
        assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
        assert!(stdout_of(&out).ends_with("gate: пройдено\n"));
    }
    fs::remove_file(repo.root.join("notes.md")).unwrap();
    let empty = gate_path(&repo, &repo.root, &base, ".");
    assert_eq!(empty.status.code(), Some(0), "{}", stderr_of(&empty));
}

const JS_EMPTY: &str = "it('a', () => {});\n";

/// `check` над JS-сімейством: знахідка в `.js`, виключені файли лише в stderr після зведення
/// непідтримуваного коду, явний виключений файл — код 2 без stdout.
#[test]
fn check_js_family_finds_empty_tests_and_reports_generated_after_unsupported() {
    let dir = local_dir("check-js-generated");
    write_at(&dir, "a.js", JS_EMPTY);
    write_at(&dir, "b.min.js", JS_EMPTY);
    write_at(
        &dir,
        "c.cjs",
        "#!/usr/bin/env node\n// @generated\nit('a', () => {});\n",
    );
    write_at(&dir, "d.py", "x\n");
    let out = run_in(Some(&dir), &["check", "."]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert_eq!(stdout_of(&out), format!("./a.js:1: empty-test: {MSG}\n"));
    assert_eq!(
        stderr_of(&out),
        "osavul: пропущено файлів коду без підтримки: .py 1\n\
         osavul: пропущено згенерованих і мініфікованих файлів: .cjs 1, .js 1\n"
    );
    assert_eq!(run_in(Some(&dir), &["check", "."]).stderr, out.stderr);

    let explicit = run_in(Some(&dir), &["check", "b.min.js"]);
    assert_eq!(explicit.status.code(), Some(2));
    assert!(explicit.stdout.is_empty());
    let err = stderr_of(&explicit);
    assert!(err.contains("b.min.js") && err.contains(".js"), "{err}");
}

/// Ціль лише з виключеним (і непідтримуваним) кодом не має виміру: код 3 в обох формах, зведення
/// `unsupported` перед `generated` усередині умови.
#[test]
fn gate_target_with_only_generated_code_is_unmeasured_in_both_forms() {
    let repo = Repo::new("gate-generated-only");
    repo.write("a.ts", FULL_TS.as_bytes());
    let base = repo.commit("base");
    fs::remove_file(repo.root.join("a.ts")).unwrap();
    repo.write("x.min.js", JS_EMPTY.as_bytes());
    repo.write("y.py", b"print(1)\n");
    let rev = repo.commit("target");
    let commit = gate(&repo, &repo.root, &base, &rev);
    let path = gate_path(&repo, &repo.root, &base, ".");
    for out in [&commit, &path] {
        assert_eq!(out.status.code(), Some(3), "{}", stderr_of(out));
        assert_eq!(stdout_of(out), UNMEASURED);
        let err = stderr_of(out);
        let unsupported = err
            .find("ціль: empty-test: пропущено файлів коду без підтримки: .py 1\n")
            .expect(&err);
        let generated = err
            .find("ціль: empty-test: пропущено згенерованих і мініфікованих файлів: .js 1\n")
            .expect(&err);
        assert!(unsupported < generated, "{err}");
    }
    assert_eq!(commit.stderr, path.stderr);
}

/// Коректний JS без знахідок — вимір (код 0); TS-анотація в `.js` цілі — фатальна помилка без
/// вердикту; порожній тест у JS дає погіршення.
#[test]
fn gate_measures_javascript_and_rejects_typescript_syntax_in_it() {
    let repo = Repo::new("gate-js-measured");
    repo.write("x.py", b"print(1)\n");
    let base = repo.commit("base");
    repo.write("ok.js", FULL_TS.as_bytes());
    let clean = repo.commit("clean js");
    repo.write("bad.js", JS_EMPTY.as_bytes());
    let worse = repo.commit("empty js test");
    repo.write("ann.js", b"let x: number = 1;\n");
    let broken = repo.commit("annotation in js");
    for out in [
        gate(&repo, &repo.root, &base, &clean),
        gate(&repo, &repo.root, &clean, &clean),
    ] {
        assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
        assert!(stdout_of(&out).ends_with("gate: пройдено\n"));
    }
    let out = gate(&repo, &repo.root, &clean, &worse);
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert!(stdout_of(&out).contains("bad.js:1: empty-test"));
    for out in [
        gate(&repo, &repo.root, &worse, &broken),
        gate_path(&repo, &repo.root, &worse, "."),
    ] {
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(stderr_of(&out).contains("ann.js"));
    }
}

/// Змішана група `.ts` + `.js` рахується в обох боках gate так само, як у `duplication`, а
/// виключений `.min.js`-партнер не дає внеску й потрапляє у зведення умови.
#[test]
fn gate_mixed_js_ts_duplication_matches_report_and_skips_generated_partner() {
    let repo = Repo::new("gate-js-dup");
    repo.write("a.ts", DUP_BLOCK.as_bytes());
    let base = repo.commit("base");
    let js = DUP_BLOCK.replace(": number", "");
    repo.write("b.js", js.as_bytes());
    repo.write("c.min.js", js.as_bytes());
    let rev = repo.commit("partners");
    let total = dup_total(&repo, &rev);
    assert!(total > 0);
    let report = repo.run(&repo.root, &["duplication", &rev]);
    let text = String::from_utf8(report.stdout.clone()).unwrap();
    assert!(
        text.contains("b.js") && !text.contains("c.min.js"),
        "{text}"
    );
    let commit = gate(&repo, &repo.root, &base, &rev);
    let path = gate_path(&repo, &repo.root, &base, ".");
    for out in [&commit, &path] {
        assert_eq!(out.status.code(), Some(1), "{}", stderr_of(out));
        let verdict = stdout_of(out);
        assert!(
            verdict.contains(&format!(
                "duplication: не пройдено: було 0, стало {total}\n"
            )),
            "{verdict}"
        );
        assert!(!verdict.contains("c.min.js"), "{verdict}");
        assert!(
            stderr_of(out).contains(
                "ціль: duplication: пропущено згенерованих і мініфікованих файлів: .js 1\n"
            ),
            "{}",
            stderr_of(out)
        );
    }
    // Шляхи знахідок у формах різняться префіксом `./`, тож байти порівнюються лише між запусками.
    assert_eq!(gate(&repo, &repo.root, &base, &rev).stdout, commit.stdout);
    assert_eq!(gate_path(&repo, &repo.root, &base, ".").stdout, path.stdout);
}

/// Виключені файли коміту потрапляють у `scope.skipped.generated` усіх звітів, що публікують
/// пропуски, поруч із непідтримуваними.
#[test]
fn commit_reports_publish_generated_counts_next_to_unsupported() {
    let repo = Repo::new("skipped-generated");
    repo.write("a.js", b"export function f() { return 1; }\n");
    repo.write("b.min.js", b"var a=1;\n");
    repo.write("sub/c.generated.mts", b"export const c = 1;\n");
    repo.write("d.go", b"package d\n");
    repo.commit("one");
    let want = serde_json::json!({"unsupported": {".go": 1}, "generated": {".js": 1, ".mts": 1}});
    for args in [
        vec!["complexity", "HEAD"],
        vec!["functions", "HEAD"],
        vec!["duplication", "HEAD"],
        vec!["hotspots", "HEAD"],
    ] {
        let out = repo.run(&repo.root, &args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert_eq!(json_of(&out)["scope"]["skipped"], want, "{args:?}");
        assert_eq!(out.stdout, repo.run(&repo.root, &args).stdout);
    }
}
