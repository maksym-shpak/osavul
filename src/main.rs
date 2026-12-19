//! Точка входу CLI: розбирає аргументи, передає роботу модулям аналізу та перетворює результат на
//! вивід і код виходу. Саму аналітику модуль не виконує; єдине читання, яке він робить сам, — байти
//! файла артефакту для `test-evidence`.

mod check;
mod complexity_report;
mod coverage_report;
mod duplication_report;
mod empty_rust_test;
mod empty_test;
mod function_history;
mod function_metrics;
mod functions_report;
mod gate;
mod generated;
mod git_history;
mod git_tree;
mod hotspots_report;
mod lcov;
mod local_tree;
mod rust_cognitive;
mod rust_coverage;
mod rust_cyclomatic;
mod rust_duplication;
mod rust_functions;
mod rust_loc;
mod rust_source;
mod source_kind;
mod test_evidence;
mod ts_cognitive;
mod ts_coverage;
mod ts_cyclomatic;
mod ts_duplication;
mod ts_functions;
mod ts_loc;
mod ts_source;

use std::env;
use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use complexity_report::Metric;

const HELP: &str = "\
osavul — статичний аналізатор коду

Використання:
  osavul --help       показати цю довідку
  osavul --version    показати назву й версію
  osavul check <файл-або-тека>
                      знайти порожні тести (правило empty-test) у поточному
                      вмісту файла чи теки на диску (рекурсивно, без .git, node_modules і
                      вкладених target): .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs
                      (і декларації .d.ts, .d.mts, .d.cts) та .rs; потрібен
                      локальний rustc, лише якщо відібрано файли .rs; файл
                      з іншим суфіксом чи виключений як згенерований або
                      мініфікований — помилка
  osavul complexity <ревізія> [--metric <cyclomatic|cognitive|loc>]
                      складність файлів .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs
                      і .rs коміту (JSON у stdout; усі метрики для всіх суфіксів); вміст береться з коміту,
                      потрібен локальний Git і запуск усередині репозиторію
  osavul complexity --path <файл-або-тека> [--metric <cyclomatic|cognitive|loc>]
                      те саме для поточного вмісту файла чи теки на диску (зокрема
                      незакомічених змін); Git не потрібен; вкладені теки target у
                      теці пропускаються для .rs, але не для решти суфіксів

  osavul duplication <ревізія>
                      дублювання коду у файлах .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs
                      і .rs коміту (JSON у stdout, методики ts-duplication і
                      rust-duplication; групи шукаються спільно серед усіх восьми
                      суфіксів JS/TS і окремо серед .rs); потрібен
                      локальний Git; rustc не потрібен
  osavul duplication --path <файл-або-тека>
                      те саме для поточного вмісту на диску; Git не потрібен;
                      вкладені теки target пропускаються для .rs, але не для
                      решти суфіксів

  osavul coverage <ревізія> --lcov <файл> [--lcov <файл>…] [--tests <шлях>…]
                      покриття рядків і гілок у файлах .ts, .tsx, .mts, .cts, .js, .jsx,
                      .mjs, .cjs і .rs коміту з готових звітів LCOV (JSON у stdout,
                      методики ts-coverage, js-coverage і rust-coverage); тести, cargo і rustc не запускаються;
                      потрібен локальний Git
  osavul coverage --path <тека> --lcov <файл> [--lcov <файл>…] [--tests <шлях>…]
                      те саме для поточного вмісту теки; Git не потрібен;
                      вкладені теки target пропускаються для .rs, але не для
                      решти суфіксів; --path приймає лише теку

  osavul gate <база> <ревізія>
  osavul gate <база> --path <тека>
                      quality gate: чи не погіршилася ревізія відносно бази.
                      Порівнює суми знахідок кожного правила check та
                      duplicatedLines (спільне дублювання JS/TS і Rust) двох комітів; друга
                      форма порівнює базу з поточним вмістом верхньої теки
                      робочого дерева (відстежувані й невідстежувані неігноровані
                      файли); потрібен локальний Git; rustc потрібен лише
                      коли для правил check відібрано .rs (duplication його
                      не потребує; сума duplicatedLines — обох мов). Рядки умов:
                      <умова>: пройдено|не пройдено: було <N>, стало <M>,
                      після порушеної — місця; останній рядок gate: <стан>

  osavul functions <ревізія>
                      функції файлів .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs і .rs
                      коміту з іменами, позиціями
                      (рядок і колонка від 1, колонки в одиницях UTF-16) та метриками
                      cyclomatic, cognitive, nesting, lines, params (JSON у stdout,
                      методики ts-functions, js-functions і rust-functions; бали розподіляють
                      ті самі бали complexity між функціями й `outside`); потрібен
                      локальний Git; rustc не потрібен
  osavul functions <ревізія> --file <шлях>
                      те саме для одного файла коміту; шлях відлічується від
                      кореня дерева коміту; немає такого звичайного файла з
                      підтримуваним суфіксом — код 2
  osavul functions --path <файл-або-тека>
                      те саме для поточного вмісту на диску; Git не потрібен;
                      Коди як у complexity: 0 — повний звіт, 1 — неповний,
                      2 — помилка до публікації

  osavul hotspots <ревізія> [--days <n>] [--limit <n>] [--changes-level <file|function>]
                      рейтинг функцій для рефакторингу: cognitive × кількість комітів
                      вікна історії (JSON у stdout). Рівень file (типово) лічить коміти,
                      що змінили файл функції; function — що створили чи змінили саму
                      функцію, звіт має historyIssues і позначку changesLevel. --days —
                      вікно в добах (типово 90), --limit — кількість записів (типово 20);
                      кожна опція не більше разу. Потрібен локальний Git. Коди: 0 — повний
                      звіт, 1 — неповний, 2 — помилка аргументів, Git чи історії

  osavul test-evidence <файл>
                      факти з готового артефакту доказів про тести версії 1
                      (локальний файл; один операнд — завжди шлях, навіть
                      `--help`): компактний JSON з одним завершальним LF у
                      stdout, тести й мережа не використовуються; Git не
                      потрібен. Приклад:
                      osavul test-evidence tests/fixtures/test-evidence/missing-b.json
                      Коди: 0 — артефакт прийнято (неповні спостереження теж
                      дають 0), 2 — помилка аргументів, читання файла чи
                      валідації артефакту (stdout порожній, шлях і причина в
                      stderr, для валідації з категорією й місцем) або відмова
                      запису чи скидання stdout (частину JSON уже могло бути
                      передано)

Усі звіти (complexity, duplication, coverage) мають замість об'єкта methodology
масив methodologies з елементами {id, version}. У scope кожного звіту масив suffixes:
[\".ts\", \".tsx\", \".mts\", \".cts\", \".js\", \".jsx\", \".mjs\", \".cjs\", \".rs\"]; методики йдуть у порядку
TypeScript, JavaScript, Rust: у complexity для кожної метрики ts-cyclomatic 2, js-cyclomatic 1,
rust-cyclomatic 1 (так само cognitive і loc), у functions ts-functions 1, js-functions 1,
rust-functions 1, у coverage ts-coverage 2, js-coverage 1, rust-coverage 1, у duplication
ts-duplication 3 і rust-duplication 1. Мову методики визначає суфікс шляху: .mts, .cts і
декларації .d.mts, .d.cts — TypeScript, чотири суфікси .js, .jsx, .mjs, .cjs — JavaScript із тими
самими правилами підрахунку, що й TypeScript (js-* версії 1 повторюють ts-*); total — сума всіх
мов. Режими розбору: .js і .jsx — JavaScript із JSX, script чи модуль за синтаксисом; .mjs —
ES-модуль, .cjs — CommonJS (обидва без JSX); .mts і .cts — TypeScript-модуль і CommonJS.
Анотації типів та інший TypeScript у звичайному JavaScript — syntax-error. rust-duplication 1
порівнює написані токени файла .rs (макроси не розгортаються, cfg не обчислюється; use і
extern crate без видимості не враховуються); дублі Rust і JS/TS між собою не утворюються, а
всі вісім суфіксів JS/TS порівнюються спільно (внески .ts і .tsx можуть змінитися через нових
партнерів); файл, що не пройшов допуск (read-error, invalid-utf8, syntax-error, nesting-limit),
робить звіт неповним.
У scope кожного звіту (також functions і hotspots) після suffixes стоїть обов'язковий об'єкт
skipped з полями unsupported і generated: кількості файлів відомого коду без підтримки виміру
та файлів, виключених як згенеровані чи мініфіковані, за суфіксами з крапкою в байтовому
порядку (лише додатні значення; без пропусків об'єкти порожні). Виключення діє лише для .js,
.jsx, .mjs, .cjs, .mts, .cts: компонент .min чи .generated безпосередньо перед розширенням,
вступний коментар із @generated або з Code generated і DO NOT EDIT, чи підтверджена щільність
мініфікованого коду (від 4096 байт, від 90 % символів у рядках від 1000 символів). Такі файли
не дають вимірів, знахідок, внесків і не псують complete; суфікси й методики залежать від
можливостей виміру, а не від складу входу. У functions --file обидва об'єкти порожні. У
coverage файли, що відповідають --tests, не враховуються; блоки LCOV відомих тестових чи
виключених файлів ігноруються, невідомий шлях із підтримуваним суфіксом (зокрема
/elsewhere/x.js) іде в unresolved.
rust-cyclomatic 1 — функції з тілом, замикання, if, while, for, loop, let … else,
гілки match, guard, && і || (макроси не розгортаються, cfg не обчислюється). rust-cognitive 1 — той самий
підхід, що й ts-cognitive: вкладеність, else if/else, match, мічені break і continue,
логічні послідовності та прямий самовиклик. rust-loc 1 — кількість рядків із хоча б одним
токеном коду (без коментарів, зокрема документаційних); файл, який syn не розбирає,
дає syntax-error, а надто глибокий чи широкий (оцінка токенів понад 704) — nesting-limit;
звіт в обох випадках неповний.
У JSX теги, атрибути й фрагменти балів складності не дають (рахуються лише вирази
у них); у loc рядок розмітки з тегом, атрибутом, дужкою чи текстом рахується, а
порожні рядки й рядки лише з {/* … */} — ні; у duplication непробільний текст JSX
порівнюється як рядковий літерал.

Опція --metric (лише в кінці виклику) обирає метрику: cyclomatic (типово,
ts-, js- і rust-cyclomatic), cognitive (ts-, js- і rust-cognitive) або loc (ts-, js- і rust-loc, розмір коду:
рядки з кодом без порожніх і коментарів); у записах файлів поле називається так
само, як метрика.

Коди завершення complexity: 0 — повний звіт, 1 — неповний звіт (JSON усе одно
у stdout), 2 — помилка аргументів, Git, коміту, шляху чи обходу (stdout порожній).
Коди завершення duplication: 0 — повний звіт, 1 — неповний звіт (JSON у stdout;
числа успішних файлів — нижня межа покриття), 2 — помилка аргументів, Git,
коміту чи шляху (stdout порожній). Наявність дублів на код не впливає.
Коди завершення coverage: 0 — повний звіт, 1 — неповний звіт (JSON у stdout),
2 — помилка аргументів, Git, шляху чи читання LCOV (stdout порожній).
--tests — шляхи від кореня (ревізії чи теки), що є тестами й не входять у
покриття (для обох мов); низьке покриття на код не впливає. rust-coverage 1: один набір
--lcov може містити записи всіх підтримуваних суфіксів; для .rs без запису SF рядки покриття —
початки інструкцій, усі непокриті; файл .rs не проходить допуск — причини read-error,
invalid-utf8, syntax-error, nesting-limit; блок .rs під текою target ігнорується.
Приклад: cargo llvm-cov --lcov --output-path lcov.info, далі
osavul coverage --path . --lcov lcov.info --tests tests.
Коди завершення gate: 0 — пройдено, 1 — не пройдено (stdout має вердикт і місця),
2 — вердикт визначити неможливо: помилка аргументів, Git, ревізії чи будь-якого
файла (stdout порожній, причини в stderr) або відмова запису, 3 — у цілі є код,
але жодна умова нічого не виміряла (наприклад, лише .py чи .tf або лише
згенерований .min.js): stdout — єдиний рядок «gate: нічого не виміряно». Порожня ціль і ціль лише з документами
порівнюються як раніше.
Коди завершення check: 0 — усі файли перевірено, знахідок немає, 1 — є знахідки,
2 — помилка (має пріоритет). Помилка аргументів, шляху чи переліку теки: stdout
порожній; помилка окремого файла: його знахідок немає, решта друкується, а
шлях і причина йдуть у stderr. Запис: <шлях>:<рядок>: empty-test: <повідомлення>.
Файли коду без підтримки (наприклад .py) код не змінюють: теку з ними check
зводить одним рядком у stderr («пропущено файлів коду без підтримки: .py 2,
.sh 1»), а наступним рядком — виключені згенеровані чи мініфіковані файли; явний такий
файл дає код 2 із шляхом, причиною, суфіксом і кількістю 1.
";

/// На Unix шлях `check` лишається нативним, щоб байтовий суфікс не залежав від UTF-8. На Windows
/// діє межа ADR-0003: лише точне подання UTF-8.
#[cfg(unix)]
fn check_arg(path: &OsString) -> Option<&std::ffi::OsStr> {
    Some(path.as_os_str())
}

#[cfg(not(unix))]
fn check_arg(path: &OsString) -> Option<&std::ffi::OsStr> {
    path.to_str().map(std::ffi::OsStr::new)
}

fn main() -> ExitCode {
    // Порівнюємо OsString, щоб аргументи поза UTF-8 теж давали код 2.
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [a] if a == "--help" => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        [a] if a == "--version" => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [c, path] if c == "check" => match check_arg(path) {
            Some(path) => check::run(path),
            None => usage_error(),
        },
        [c, flag, path] if c == "complexity" && flag == "--path" => emit(
            complexity_report::measure_local(std::path::Path::new(path), Metric::Cyclomatic),
        ),
        [c, flag, path, opt, value] if c == "complexity" && flag == "--path" => {
            match parse_metric(opt, value) {
                Some(metric) => emit(complexity_report::measure_local(
                    std::path::Path::new(path),
                    metric,
                )),
                None => usage_error(),
            }
        }
        // Один операнд — завжди ревізія, навіть якщо він схожий на прапорець.
        [c, rev] if c == "complexity" => match rev.to_str() {
            Some(rev) => emit(complexity_report::measure(rev, Metric::Cyclomatic)),
            None => usage_error(),
        },
        [c, rev, opt, value] if c == "complexity" => match (rev.to_str(), parse_metric(opt, value))
        {
            (Some(rev), Some(metric)) => emit(complexity_report::measure(rev, metric)),
            _ => usage_error(),
        },
        [c, flag, path] if c == "duplication" && flag == "--path" => emit(
            duplication_report::measure_local(std::path::Path::new(path)),
        ),
        [c, rev] if c == "duplication" => match rev.to_str() {
            Some(rev) => emit(duplication_report::measure(rev)),
            None => usage_error(),
        },
        [c, flag, path] if c == "functions" && flag == "--path" => {
            emit(functions_report::measure_local(std::path::Path::new(path)))
        }
        [c, rev, flag, key] if c == "functions" && flag == "--file" => match rev.to_str() {
            Some(rev) => emit(functions_report::measure_file(
                rev,
                &local_tree::os_bytes(key),
            )),
            None => usage_error(),
        },
        [c, rev] if c == "functions" => match rev.to_str() {
            Some(rev) => emit(functions_report::measure(rev)),
            None => usage_error(),
        },
        [c, rest @ ..] if c == "hotspots" => match hotspots_report::parse_options(rest) {
            Some(options) => emit(hotspots_report::measure(&options)),
            None => usage_error(),
        },
        [c, path] if c == "test-evidence" => emit(test_evidence_facts(path)),
        [c, rest @ ..] if c == "coverage" => coverage(rest),
        [c, base, flag, dir] if c == "gate" && flag == "--path" => gate(base, dir, true),
        [c, base, rev] if c == "gate" && rev != "--path" => gate(base, rev, false),
        _ => usage_error(),
    }
}

/// Розбирає аргументи `coverage`: селектор джерела (`--path <тека>` або ревізія), далі `--lcov` з
/// одним операндом на кожну появу та `--tests` з одним або кількома операндами.
///
/// Операнди `--tests` закінчуються на першому аргументі, що починається з `--`. Хоча б один
/// `--lcov` обов'язковий; будь-яка інша форма дає код 2.
fn coverage(args: &[OsString]) -> ExitCode {
    let (path_mode, source, rest) = match args {
        [flag, path, rest @ ..] if flag == "--path" => (true, path, rest),
        [rev, rest @ ..] => (false, rev, rest),
        [] => return usage_error(),
    };
    let mut lcov: Vec<&std::ffi::OsStr> = Vec::new();
    let mut tests: Vec<&std::ffi::OsStr> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        if rest[i] == "--lcov" {
            match rest.get(i + 1) {
                Some(v) => lcov.push(v),
                None => return usage_error(),
            }
            i += 2;
        } else if rest[i] == "--tests" {
            let start = i + 1;
            i = start;
            while i < rest.len() && !rest[i].to_string_lossy().starts_with("--") {
                tests.push(&rest[i]);
                i += 1;
            }
            if i == start {
                return usage_error();
            }
        } else {
            return usage_error();
        }
    }
    if lcov.is_empty() {
        return usage_error();
    }
    let tests = match coverage_report::parse_tests(&tests) {
        Ok(t) => t,
        Err(reason) => {
            let _ = writeln!(std::io::stderr(), "osavul: {reason}; див. `osavul --help`");
            return ExitCode::from(2);
        }
    };
    if path_mode {
        emit(coverage_report::measure_local(
            std::path::Path::new(source),
            &lcov,
            tests,
        ))
    } else {
        match source.to_str() {
            Some(rev) => emit(coverage_report::measure(rev, &lcov, tests)),
            None => usage_error(),
        }
    }
}

/// Публікує вердикт gate: спершу діагностики, потім готовий буфер. Код 1 тут — це вердикт, а не
/// неповнота, тому `emit` не підходить.
fn gate(base: &OsString, target: &OsString, path_mode: bool) -> ExitCode {
    let Some(base) = base.to_str() else {
        return usage_error();
    };
    // Аргумент теки лишається нативним шляхом; текстовим мусить бути лише ревізія.
    let result = if path_mode {
        gate::compare_worktree(base, target)
    } else if let Some(rev) = target.to_str() {
        gate::compare_commits(base, rev)
    } else {
        return usage_error();
    };
    match result {
        Ok(verdict) => {
            // Діагностики мають бути доставлені до публікації вердикту.
            let mut stderr = std::io::stderr();
            for warning in &verdict.warnings {
                if writeln!(stderr, "osavul: {warning}").is_err() {
                    return ExitCode::from(2);
                }
            }
            if stderr.flush().is_err() {
                return ExitCode::from(2);
            }
            let mut stdout = std::io::stdout().lock();
            if let Err(e) = stdout
                .write_all(&verdict.stdout)
                .and_then(|()| stdout.flush())
            {
                let _ = writeln!(std::io::stderr(), "osavul: не вдалося записати звіт: {e}");
                return ExitCode::from(2);
            }
            ExitCode::from(verdict.code)
        }
        Err(reasons) => {
            let mut stderr = std::io::stderr();
            for reason in reasons {
                let _ = writeln!(stderr, "osavul: {reason}");
            }
            ExitCode::from(2)
        }
    }
}

fn parse_metric(opt: &OsString, value: &OsString) -> Option<Metric> {
    if opt != "--metric" {
        return None;
    }
    match value.to_str()? {
        "cyclomatic" => Some(Metric::Cyclomatic),
        "cognitive" => Some(Metric::Cognitive),
        "loc" => Some(Metric::Loc),
        _ => None,
    }
}

/// Читає артефакт доказів про тести й повертає готові байти ядра. Ознака `complete` тут означає
/// лише успішне обчислення (код 0), а не повноту спостережень.
fn test_evidence_facts(path: &OsString) -> Result<complexity_report::Report, String> {
    let shown = std::path::Path::new(path).display();
    let bytes = std::fs::read(path).map_err(|e| format!("{shown}: {e}"))?;
    let json = test_evidence::compute(&bytes).map_err(|e| format!("{shown}: {e}"))?;
    Ok(complexity_report::Report {
        json,
        complete: true,
    })
}

/// Друкує готовий звіт у `stdout` і повертає код виходу: 0 для повного звіту, 1 для неповного, 2
/// для помилки. Помилку, виявлену до публікації, супроводжує порожній `stdout`; за відмови запису
/// чи скидання частину байтів уже могло бути передано. Причина завжди йде в `stderr`.
fn emit(result: Result<complexity_report::Report, String>) -> ExitCode {
    match result {
        Ok(report) => {
            let mut stdout = std::io::stdout().lock();
            if let Err(e) = stdout.write_all(&report.json).and_then(|()| stdout.flush()) {
                let _ = writeln!(std::io::stderr(), "osavul: не вдалося записати звіт: {e}");
                return ExitCode::from(2);
            }
            ExitCode::from(u8::from(!report.complete))
        }
        Err(reason) => {
            let _ = writeln!(std::io::stderr(), "osavul: {reason}");
            ExitCode::from(2)
        }
    }
}

fn usage_error() -> ExitCode {
    let _ = writeln!(
        std::io::stderr(),
        "osavul: непідтримувані аргументи; див. `osavul --help`"
    );
    ExitCode::from(2)
}

#[cfg(test)]
mod test_support {
    use std::path::Path;

    use crate::complexity_report::FileInput;

    pub fn file(path: &[u8], content: &[u8]) -> FileInput {
        FileInput {
            path: path.to_vec(),
            content: Ok(content.to_vec()),
        }
    }

    /// Текст фрагмента `name` файла корпусу: рядки після маркера `prefix+name` до наступного маркера.
    pub fn fragment_marked(dir: &Path, file: &str, name: &str, prefix: &str) -> String {
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        let marker = format!("{prefix}{name}");
        let mut lines = text.lines();
        assert!(lines.any(|l| l == marker), "немає фрагмента {file}#{name}");
        let mut out = String::new();
        for line in lines.take_while(|l| !l.starts_with(prefix)) {
            out.push_str(line);
            out.push('\n');
        }
        out
    }
}
