//! Rust-реалізація правила `empty-test`: синтаксис перевіряє локальний `rustc`, а межі
//! функцій, атрибутів і тіл шукає вузький обхід токенів того самого тексту.

use std::io::Write;

use crate::check::DetectError;
use std::process::{Command, Stdio};

/// Повертає фізичні номери рядків `fn` порожніх тестів у порядку появи.
///
/// `Err`, якщо `rustc` не запустився, текст не розбирається або дужки незбалансовані.
pub fn find_empty_tests(source: &str) -> Result<Vec<usize>, DetectError> {
    check_syntax(source)?;
    scan(source).map_err(DetectError::file)
}

/// Чистий аналіз тексту без запуску `rustc`: знімає один початковий BOM, лексує, зіставляє дужки
/// й обходить елементи. Передумова — текст уже пройшов `check_syntax`; без неї лексер не гарантує
/// осмисленого результату. Повертає рядки `fn` у порядку появи або причину відмови для файла.
fn scan(source: &str) -> Result<Vec<usize>, String> {
    let tokens = lex(source.strip_prefix('\u{feff}').unwrap_or(source))?;
    let close_of = match_groups(&tokens)?;
    let mut lines = Vec::new();
    walk_items(&tokens, &close_of, 0, tokens.len(), &mut lines);
    Ok(lines)
}

pub fn probe() -> Result<(), DetectError> {
    check_syntax("fn main() {}\n")
}

/// Перевіряє синтаксис через локальний `rustc`; `Err` — `rustc` не запустився або відхилив текст.
fn check_syntax(source: &str) -> Result<(), DetectError> {
    // -Z потребує RUSTC_BOOTSTRAP; змінна ставиться лише дочірньому процесу.
    let mut child = Command::new("rustc")
        .args(["--edition", "2024", "-Z", "parse-crate-root-only", "-"])
        .env("RUSTC_BOOTSTRAP", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| DetectError::tool(format!("не вдалося запустити локальний rustc: {e}")))?;
    let mut stdin = child.stdin.take().expect("stdin запитано");
    let data = source.as_bytes().to_vec();
    // Окремий потік, щоб великий вхід не заблокував обмін через канали.
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let out = child
        .wait_with_output()
        .map_err(|e| DetectError::tool(format!("rustc не завершився коректно: {e}")))?;
    let _ = writer.join();
    if out.status.success() {
        Ok(())
    } else if out.status.code().is_none() {
        // Аварійне завершення сигналом — збій інструмента, а не відхилення синтаксису файла.
        Err(DetectError::tool(format!(
            "rustc аварійно завершився ({}) під час розбору",
            out.status
        )))
    } else {
        let diag = String::from_utf8_lossy(&out.stderr);
        let required = match pinned_channel() {
            Some(v) => format!("rustc {v}"),
            None => "rustc з rust-toolchain.toml".to_string(),
        };
        Err(DetectError::file(format!(
            "розбір не вдався (потрібен {required} із режимом -Z parse-crate-root-only):\n{}",
            diag.trim_end()
        )))
    }
}

/// Конфіг вбудовано під час компіляції, щоб бінарник не залежав від файлів робочої теки.
const TOOLCHAIN_CONFIG: &str = include_str!("../rust-toolchain.toml");

fn pinned_channel() -> Option<&'static str> {
    channel_from_config(TOOLCHAIN_CONFIG)
}

/// Значення однорядкового `channel = "..."` у секції `[toolchain]`; кінцевий коментар ігнорується.
fn channel_from_config(config: &str) -> Option<&str> {
    let mut in_toolchain = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_toolchain = line.starts_with("[toolchain]");
            continue;
        }
        if !in_toolchain {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "channel"
        {
            let rest = value.trim().strip_prefix('"')?;
            let (channel, _) = rest.split_once('"')?;
            return (!channel.is_empty()).then_some(channel);
        }
    }
    None
}

#[derive(Debug, PartialEq)]
enum Kind {
    Ident(String),
    Punct(char),
    Literal,
    Open(char),
    Close,
    DocOuter,
    DocInner,
}

struct Token {
    kind: Kind,
    line: usize,
}

/// Пробіл або знак напрямку `\u{200e}`/`\u{200f}`, який не може входити до ідентифікатора.
fn is_pattern_ws(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{200e}' | '\u{200f}')
}

/// Передумова: текст уже пройшов розбір `rustc`, тому поза літералами й коментарями будь-який
/// не-ASCII символ, що не є пробілом, належить ідентифікатору. Тож таблиці XID Unicode не потрібні.
fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic() || (!c.is_ascii() && !is_pattern_ws(c))
}

/// Діє та сама передумова, що й для `is_ident_start`.
fn is_ident_continue(c: char) -> bool {
    c == '_' || c.is_ascii_alphanumeric() || (!c.is_ascii() && !is_pattern_ws(c))
}

/// Позиція в символах і фізичний рядок (від 1). Рядок змінюється лише через `advance_to`,
/// тому кожен LF у пройденому діапазоні — включно з CRLF, літералами та коментарями —
/// враховується рівно один раз.
struct Cursor<'a> {
    c: &'a [char],
    pos: usize,
    line: usize,
}

impl Cursor<'_> {
    fn advance_to(&mut self, end: usize) {
        let end = end.min(self.c.len());
        self.line += self.c[self.pos..end].iter().filter(|&&x| x == '\n').count();
        self.pos = end;
    }
}

/// Результат сканера: вид токена (`None` — пропуск) і позиція після лексеми.
/// `Err` — лексема не закрита; рядок помилки визначає цикл `lex` за початком лексеми.
type Scan = Result<(Option<Kind>, usize), ()>;

/// Кінець рядкового коментаря, що починається в `at`: позиція LF (його лишено наступному
/// кроку) або кінець входу.
fn line_comment_end(c: &[char], at: usize) -> usize {
    c[at..]
        .iter()
        .position(|&x| x == '\n')
        .map_or(c.len(), |p| at + p)
}

/// Кінець вкладеного блокового коментаря, що починається в `at`, або `None`, якщо він не
/// закритий. Що робити з незакриттям, вирішує викликач.
fn block_comment_end(c: &[char], at: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = at;
    while i < c.len() {
        if c[i] == '/' && c.get(i + 1) == Some(&'*') {
            depth += 1;
            i += 2;
        } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Після `#!` пропускає пробіли, знаки напрямку та коментарі (рядкові, блокові, зокрема
/// документаційні) й повертає позицію наступного значущого символа. Незакритий блоковий
/// коментар доводить позицію до кінця входу. Основний курсор перегляд не рухає.
fn skip_trivia(c: &[char], mut j: usize) -> usize {
    loop {
        match (c.get(j), c.get(j + 1)) {
            (Some(&x), _) if is_pattern_ws(x) => j += 1,
            (Some('/'), Some('/')) => j = line_comment_end(c, j),
            (Some('/'), Some('*')) => j = block_comment_end(c, j).unwrap_or(c.len()),
            _ => return j,
        }
    }
}

/// Позиція, з якої починається основне лексування: після `#!` і значущого `[` — початок
/// тексту (внутрішній атрибут), інакше це shebang і пропускається лише перший рядок (до LF).
fn header_start(c: &[char]) -> usize {
    if c.starts_with(&['#', '!']) && c.get(skip_trivia(c, 2)) != Some(&'[') {
        line_comment_end(c, 0)
    } else {
        0
    }
}

fn lex(src: &str) -> Result<Vec<Token>, String> {
    let c: Vec<char> = src.chars().collect();
    let mut cur = Cursor {
        c: &c,
        pos: header_start(&c),
        line: 1,
    };
    let mut out = Vec::new();
    while cur.pos < c.len() {
        let line = cur.line;
        let (kind, end) =
            scan_token(&c, cur.pos).map_err(|()| format!("лексична помилка біля рядка {line}"))?;
        cur.advance_to(end);
        if let Some(kind) = kind {
            out.push(Token { kind, line });
        }
    }
    Ok(out)
}

/// Сканує одну лексему з позиції `i < c.len()`.
fn scan_token(c: &[char], i: usize) -> Scan {
    let ch = c[i];
    let next = c.get(i + 1).copied();
    match ch {
        _ if ch.is_whitespace() => Ok((None, i + 1)),
        '/' if next == Some('/') => Ok(scan_line_comment(c, i)),
        '/' if next == Some('*') => scan_block_comment(c, i),
        _ if is_ident_start(ch) => scan_word(c, i),
        _ if ch.is_ascii_digit() => Ok((Some(Kind::Literal), ident_end(c, i))),
        '"' => literal(skip_string(c, i, None)),
        '\'' => scan_quote(c, i),
        '(' | '[' | '{' => Ok((Some(Kind::Open(ch)), i + 1)),
        ')' | ']' | '}' => Ok((Some(Kind::Close), i + 1)),
        _ => Ok((Some(Kind::Punct(ch)), i + 1)),
    }
}

fn literal(end: Option<usize>) -> Scan {
    end.map(|e| (Some(Kind::Literal), e)).ok_or(())
}

fn ident_end(c: &[char], from: usize) -> usize {
    from + c[from..]
        .iter()
        .take_while(|&&x| is_ident_continue(x))
        .count()
}

/// `////` не є документаційним коментарем; `///` — зовнішній, `//!` — внутрішній.
fn scan_line_comment(c: &[char], i: usize) -> (Option<Kind>, usize) {
    let kind = match (c.get(i + 2), c.get(i + 3)) {
        (Some('/'), Some('/')) => None,
        (Some('/'), _) => Some(Kind::DocOuter),
        (Some('!'), _) => Some(Kind::DocInner),
        _ => None,
    };
    (kind, line_comment_end(c, i))
}

/// `/**/` і `/***` не є документаційними; `/**` — зовнішній, `/*!` — внутрішній.
fn scan_block_comment(c: &[char], i: usize) -> Scan {
    let kind = match (c.get(i + 2), c.get(i + 3)) {
        (Some('*'), Some('*' | '/')) => None,
        (Some('*'), _) => Some(Kind::DocOuter),
        (Some('!'), _) => Some(Kind::DocInner),
        _ => None,
    };
    block_comment_end(c, i).map(|e| (kind, e)).ok_or(())
}

fn scan_word(c: &[char], i: usize) -> Scan {
    let j = ident_end(c, i);
    let word: String = c[i..j].iter().collect();
    if let Some(end) = prefixed_string(c, &word, j)? {
        return Ok((Some(Kind::Literal), end));
    }
    let next = c.get(j).copied();
    if word == "r" && next == Some('#') && c.get(j + 1).is_some_and(|&x| is_ident_start(x)) {
        let k = ident_end(c, j + 1);
        let raw_name: String = c[j + 1..k].iter().collect();
        return Ok((Some(Kind::Ident(format!("r#{raw_name}"))), k));
    }
    if word == "b" && next == Some('\'') {
        return literal(skip_char(c, j));
    }
    Ok((Some(Kind::Ident(word)), j))
}

/// Якщо `word` (довжиною до `j`) є префіксом рядка (`r`, `b`, `br`, `c`, `cr`) і далі йде
/// лапка (для сирих — після решіток), повертає позицію після рядка. `Ok(None)` — це не
/// рядок (зокрема `r#ident`); `Err` — рядок не закрито.
fn prefixed_string(c: &[char], word: &str, j: usize) -> Result<Option<usize>, ()> {
    let raw = word.ends_with('r');
    let next = c.get(j).copied();
    let opens = next == Some('"') || (next == Some('#') && raw);
    if !matches!(word, "r" | "b" | "br" | "c" | "cr") || !opens {
        return Ok(None);
    }
    let hashes = if raw {
        c[j..].iter().take_while(|&&x| x == '#').count()
    } else {
        0
    };
    let k = j + hashes;
    if c.get(k) != Some(&'"') {
        return Ok(None);
    }
    skip_string(c, k, raw.then_some(hashes)).map(Some).ok_or(())
}

/// Апостроф: символьний літерал (екранований або з закривальним апострофом через символ) чи
/// лайфтайм, який дає лише пунктуацію `'`; ім'я лайфтайму поглинається.
fn scan_quote(c: &[char], i: usize) -> Scan {
    if c.get(i + 1) == Some(&'\\') || c.get(i + 2) == Some(&'\'') {
        literal(skip_char(c, i))
    } else {
        Ok((Some(Kind::Punct('\'')), ident_end(c, i + 1)))
    }
}

/// `at` вказує на відкривальну лапку; повертає позицію після рядка. Рядки не рахує:
/// це робить курсор за пройденим діапазоном.
fn skip_string(c: &[char], at: usize, raw_hashes: Option<usize>) -> Option<usize> {
    let mut i = at + 1;
    loop {
        let ch = *c.get(i)?;
        match raw_hashes {
            None if ch == '\\' => {
                i += 2;
                continue;
            }
            None if ch == '"' => return Some(i + 1),
            Some(h) if ch == '"' && (1..=h).all(|k| c.get(i + k) == Some(&'#')) => {
                return Some(i + 1 + h);
            }
            _ => {}
        }
        i += 1;
    }
}

/// `at` вказує на відкривальний апостроф.
fn skip_char(c: &[char], at: usize) -> Option<usize> {
    let mut i = at + 1;
    loop {
        match *c.get(i)? {
            '\\' => i += 2,
            '\'' => return Some(i + 1),
            '\n' => return None,
            _ => i += 1,
        }
    }
}

/// Для кожної відкривальної дужки — індекс парної закривальної.
fn match_groups(tokens: &[Token]) -> Result<Vec<usize>, String> {
    let mut close_of = vec![usize::MAX; tokens.len()];
    let mut stack = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        match t.kind {
            Kind::Open(_) => stack.push(i),
            Kind::Close => {
                let open = stack.pop().ok_or("незбалансовані дужки")?;
                close_of[open] = i;
            }
            _ => {}
        }
    }
    if stack.is_empty() {
        Ok(close_of)
    } else {
        Err("незбалансовані дужки".into())
    }
}

fn is_ident(t: &Token, name: &str) -> bool {
    matches!(&t.kind, Kind::Ident(s) if s == name)
}

fn is_open(t: &Token, ch: char) -> bool {
    t.kind == Kind::Open(ch)
}

/// Пропускає елемент без розбору: до `;` на верхньому рівні або до першої групи `{}`.
fn skip_item(tokens: &[Token], close_of: &[usize], mut i: usize, end: usize) -> usize {
    while i < end {
        match tokens[i].kind {
            Kind::Open('{') => return close_of[i] + 1,
            Kind::Open(_) => i = close_of[i] + 1,
            Kind::Punct(';') => return i + 1,
            _ => i += 1,
        }
    }
    end
}

struct Prefix {
    /// Межі `[`..`]` зовнішніх атрибутів; внутрішні (`#![..]`, `//!`) не рахуються.
    outer_attrs: Vec<(usize, usize)>,
    has_doc: bool,
    /// Немає `async`, `const`, `unsafe` й `extern`.
    plain: bool,
}

/// Результат пошуку тіла `fn`: індекс `{` або позиція, з якої продовжується обхід.
enum Body {
    Open(usize),
    Resume(usize),
}

/// Індекс `[` атрибута, що починається з `#` в `at`, і ознака внутрішнього атрибута.
fn attr_bracket(tokens: &[Token], at: usize) -> Option<(usize, bool)> {
    let inner = tokens
        .get(at + 1)
        .is_some_and(|t| t.kind == Kind::Punct('!'));
    let br = at + 1 + usize::from(inner);
    tokens
        .get(br)
        .is_some_and(|t| is_open(t, '['))
        .then_some((br, inner))
}

fn read_attrs(tokens: &[Token], close_of: &[usize], mut i: usize, end: usize) -> (Prefix, usize) {
    let mut prefix = Prefix {
        outer_attrs: Vec::new(),
        has_doc: false,
        plain: true,
    };
    while i < end {
        match tokens[i].kind {
            Kind::DocInner => i += 1,
            Kind::DocOuter => {
                prefix.has_doc = true;
                i += 1;
            }
            Kind::Punct('#') => {
                let Some((br, inner)) = attr_bracket(tokens, i) else {
                    break;
                };
                if !inner {
                    prefix.outer_attrs.push((br, close_of[br]));
                }
                i = close_of[br] + 1;
            }
            _ => break,
        }
    }
    (prefix, i)
}

/// Чи є токен `i` кваліфікатором `async`/`const`/`unsafe` перед `fn` або іншим кваліфікатором.
fn is_fn_qualifier(tokens: &[Token], i: usize) -> bool {
    let is_word = |t: &Token, words: &[&str]| words.iter().any(|w| is_ident(t, w));
    is_word(&tokens[i], &["async", "const", "unsafe"])
        && tokens
            .get(i + 1)
            .is_some_and(|t| is_word(t, &["fn", "async", "const", "unsafe", "extern"]))
}

fn read_qualifiers(
    tokens: &[Token],
    close_of: &[usize],
    mut i: usize,
    end: usize,
) -> (bool, usize) {
    if is_ident(&tokens[i], "pub") {
        i += 1;
        if i < end && is_open(&tokens[i], '(') {
            i = close_of[i] + 1;
        }
    }
    let mut plain = true;
    while i < end {
        if is_ident(&tokens[i], "extern") {
            plain = false;
            i += 1;
            // ABI-рядок
            if tokens.get(i).is_some_and(|t| t.kind == Kind::Literal) {
                i += 1;
            }
        } else if is_fn_qualifier(tokens, i) {
            plain = false;
            i += 1;
        } else {
            break;
        }
    }
    (plain, i)
}

/// `m! { .. }` у типі повернення (група в `j`) — не тіло; `-> ! {` — тіло.
fn is_macro_group(tokens: &[Token], j: usize) -> bool {
    j >= 2 && tokens[j - 1].kind == Kind::Punct('!') && matches!(tokens[j - 2].kind, Kind::Ident(_))
}

/// Шукає тіло `fn` після ключового слова в `fn_idx`. Групи пропускає цілком, `{` у кутових дужках
/// (const generics) — теж. Без тіла (`;` або кінець діапазону) повертає позицію після роздільника.
fn find_body(tokens: &[Token], close_of: &[usize], fn_idx: usize, end: usize) -> Body {
    let mut depth = 0usize;
    let mut j = fn_idx + 1;
    while j < end {
        match &tokens[j].kind {
            Kind::Open('{') if depth == 0 && !is_macro_group(tokens, j) => return Body::Open(j),
            Kind::Open(_) => {
                j = close_of[j] + 1;
                continue;
            }
            Kind::Punct('<') => depth += 1,
            // `->` і `=>` не закривають кутові дужки.
            Kind::Punct('>') if !matches!(tokens[j - 1].kind, Kind::Punct('-' | '=')) => {
                depth = depth.saturating_sub(1)
            }
            Kind::Punct(';') if depth == 0 => break,
            _ => {}
        }
        j += 1;
    }
    Body::Resume(j + 1)
}

fn is_empty_test(tokens: &[Token], prefix: &Prefix, open: usize, close: usize) -> bool {
    let is_test_attr = match prefix.outer_attrs[..] {
        [(o, c)] => c == o + 2 && is_ident(&tokens[o + 1], "test"),
        _ => false,
    };
    prefix.plain && !prefix.has_doc && is_test_attr && close == open + 1
}

fn walk_fn(
    tokens: &[Token],
    close_of: &[usize],
    fn_idx: usize,
    end: usize,
    prefix: &Prefix,
    found: &mut Vec<usize>,
) -> usize {
    match find_body(tokens, close_of, fn_idx, end) {
        Body::Resume(next) => next,
        Body::Open(open) => {
            let close = close_of[open];
            if is_empty_test(tokens, prefix, open, close) {
                found.push(tokens[fn_idx].line);
            }
            close + 1
        }
    }
}

/// Обходить елементи діапазону токенів `i..end` і рекурсивно входить у вбудовані `mod { .. }`.
///
/// Знахідка — звичайна `fn` без `async`, `const`, `unsafe` й `extern`, з єдиним зовнішнім атрибутом
/// `#[test]`, без doc-коментаря й з порожнім тілом `{}`. До `found` потрапляє рядок ключового слова
/// `fn`.
fn walk_items(
    tokens: &[Token],
    close_of: &[usize],
    mut i: usize,
    end: usize,
    found: &mut Vec<usize>,
) {
    while i < end {
        let (mut prefix, next) = read_attrs(tokens, close_of, i, end);
        if next >= end {
            return;
        }
        let (plain, next) = read_qualifiers(tokens, close_of, next, end);
        prefix.plain = plain;
        if next >= end {
            return;
        }
        i = if is_ident(&tokens[next], "fn") {
            walk_fn(tokens, close_of, next, end, &prefix, found)
        } else if is_ident(&tokens[next], "mod")
            && tokens.get(next + 2).is_some_and(|t| is_open(t, '{'))
        {
            let open = next + 2;
            walk_items(tokens, close_of, open + 1, close_of[open], found);
            close_of[open] + 1
        } else {
            skip_item(tokens, close_of, next, end)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(src: &str) -> Vec<usize> {
        scan(src).unwrap_or_else(|e| panic!("{e}: {src:?}"))
    }

    fn check_table(cases: &[(&str, &str, Vec<usize>)]) {
        for (case, src, want) in cases {
            assert_eq!(&lines(src), want, "{case}");
        }
    }

    #[test]
    fn physical_line_survives_escaped_lf_and_raw_string_quotes() {
        check_table(&[
            (
                "екранований LF",
                "const S: &str = \"a\\\n b\";\n#[test] fn a() {}\n",
                vec![3],
            ),
            (
                "сирий рядок із проміжною лапкою",
                "const S: &str = r##\"a\n\"#\nb\"##;\n#[test] fn a() {}\n",
                vec![4],
            ),
        ]);
    }

    #[test]
    fn comment_kinds_decide_doc_and_body_emptiness() {
        check_table(&[
            (
                "зовнішній doc виключає",
                "/** doc */\n#[test] fn a() {}",
                vec![],
            ),
            (
                "порожній блоковий коментар",
                "/**/ #[test] fn a() {}",
                vec![1],
            ),
            (
                "три зірочки — звичайний",
                "/*** x */\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "чотири скісні — звичайний",
                "////\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "внутрішній doc у тілі",
                "#[test] fn a() { /*! d */ }",
                vec![],
            ),
            (
                "звичайний коментар у тілі",
                "#[test] fn a() { /* c */ // d\n }",
                vec![1],
            ),
        ]);
    }

    #[test]
    fn header_view_chooses_between_shebang_and_inner_attribute() {
        check_table(&[
            (
                "вкладений коментар, далі не `[` — shebang",
                "#!/* /* n */ */ #[test] fn a() {}\n#[test] fn b() {}",
                vec![2],
            ),
            (
                "вкладений коментар, далі `[` — атрибут",
                "#!/* /* n */ */[x] #[test] fn a() {}",
                vec![1],
            ),
            (
                "багаторядковий коментар заголовка",
                "#!/* /* x\n */ */[allow(x)]\n#[test] fn a() {}",
                vec![3],
            ),
            (
                "рядковий коментар у заголовку",
                "#!// c\n[x]\n#[test] fn a() {}",
                vec![3],
            ),
            (
                "знак напрямку в заголовку, shebang",
                "#!\u{200e}\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "знак напрямку в заголовку, shebang 200f",
                "#!\u{200f}\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "знак напрямку перед `[`",
                "#!\u{200e}[x]\n#[test] fn a() {}",
                vec![],
            ),
            (
                "знак напрямку 200f перед `[`",
                "#!\u{200f}[x]\n#[test] fn a() {}",
                vec![],
            ),
            (
                "знак напрямку між атрибутом і fn",
                "#[test] \u{200e} fn a() {}",
                vec![],
            ),
            (
                "знак напрямку 200f між атрибутом і fn",
                "#[test] \u{200f} fn a() {}",
                vec![],
            ),
        ]);
    }

    #[test]
    fn word_and_literal_boundaries_do_not_swallow_next_test() {
        check_table(&[
            ("сире ім'я функції", "#[test] fn r#a() {}", vec![1]),
            (
                "сирий ідентифікатор в атрибуті",
                "#[r#test] fn a() {}",
                vec![],
            ),
            (
                "байтовий символ",
                "const A: u8 = b'}';\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "екранований символ",
                "const A: char = '\\'';\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "C-рядок",
                "const A: &CStr = c\"}\";\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "сирий C-рядок",
                "const A: &CStr = cr#\"}\"#;\n#[test] fn a() {}",
                vec![2],
            ),
        ]);
    }

    #[test]
    fn item_boundaries_find_body_and_continue_after_bodiless_items() {
        check_table(&[
            ("pub(in crate)", "#[test] pub(in crate) fn a() {}", vec![1]),
            (
                "unsafe extern з ABI",
                "#[test] unsafe extern \"C\" fn a() {}",
                vec![],
            ),
            (
                "фігурні дужки в const-параметрі",
                "#[test] fn a<const N: usize = { 1 }>() {}",
                vec![1],
            ),
            (
                "фігурні дужки в where",
                "#[test] fn a() where [(); { 1 }]: Sized {}",
                vec![1],
            ),
            (
                "стрілка у вкладеному типі",
                "#[test] fn a() -> Box<dyn Fn() -> u8> {}",
                vec![1],
            ),
            (
                "після trait",
                "trait T { fn f(); }\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "після блоку extern",
                "extern \"C\" { fn f(); }\n#[test] fn a() {}",
                vec![2],
            ),
            (
                "два на одному рядку",
                "#[test] fn a() {} #[test] fn b() {}",
                vec![1, 1],
            ),
        ]);
    }

    #[test]
    fn rejections_report_start_line_or_unbalanced_groups() {
        for (case, src, want) in [
            (
                "незакритий коментар",
                "\n\n/* x /* y */\n",
                "лексична помилка біля рядка 3",
            ),
            (
                "незакритий рядок",
                "\n\"abc",
                "лексична помилка біля рядка 2",
            ),
            (
                "символ з escape на початку",
                "\n'\\",
                "лексична помилка біля рядка 2",
            ),
            ("зайва закривальна", "}", "незбалансовані дужки"),
            ("незакрита відкривальна", "fn a() {", "незбалансовані дужки"),
        ] {
            assert_eq!(scan(src).unwrap_err(), want, "{case}");
        }
    }
}
