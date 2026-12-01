//! Спільний допуск Rust-файла для всіх методик `rust-*`: заголовок, одноразове лексування, міра
//! вартості токенів до створення буфера `syn`, розбір і пофайлове звільнення позицій.
//!
//! Порядок причин після читання: `invalid-utf8`, лексичний `syntax-error`, `nesting-limit`,
//! граматичний `syntax-error`. Лексер і деструктор `proc-macro2` працюють на явному стеку, а
//! рекурсивну побудову `TokenBuffer` та розбір `syn` обмежує міра. Межа не залежить від розміру
//! стека головного потоку: увесь життєвий цикл файла має виконуватися на потоці з `on_worker`.

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};

use crate::ts_source::ScoreError;

/// Найбільша допустима оцінка потоку токенів (включно).
pub const LIMIT: u64 = 704;

/// Стек робочого потоку: прототип використав до ~24 МіБ на межі, решта — запас.
const STACK_BYTES: usize = 64 * 1024 * 1024;

/// Допущений файл: підготовлений зріз, ті самі токени, що пішли в розбір, і дерево.
pub struct Parsed<'a> {
    pub body: &'a str,
    pub tokens: TokenStream,
    pub file: syn::File,
}

/// Виконує `f` на потоці зі стеком 64 МіБ. `Err` — не вдалося створити потік (фатальна відмова).
pub fn on_worker<R: Send>(f: impl FnOnce() -> R + Send) -> Result<R, String> {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("osavul-rust".into())
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, f)
            .map_err(|e| format!("не вдалося створити робочий потік: {e}"))?;
        handle
            .join()
            .map_err(|payload| std::panic::resume_unwind(payload))
    })
}

/// Допускає файл і виконує `measure` над ним. Дерево, токени й позиції вибувають до очищення карти
/// позицій `proc-macro2` (також при відмові), тому `R` не повинен посилатися на них.
pub fn with_file<R>(
    content: &[u8],
    measure: impl FnOnce(&Parsed<'_>) -> R,
) -> Result<R, ScoreError> {
    // Оголошений першим, тож вибуває останнім.
    let _release = SpanRelease;
    let text = std::str::from_utf8(content).map_err(|_| ScoreError::InvalidUtf8)?;
    let (body, shebang) = split_header(text);
    let tokens: TokenStream = body.parse().map_err(|_| ScoreError::Syntax)?;
    if cost(&tokens) > LIMIT {
        return Err(ScoreError::NestingLimit);
    }
    let mut file: syn::File = syn::parse2(tokens.clone()).map_err(|_| ScoreError::Syntax)?;
    file.shebang = shebang.map(str::to_string);
    let parsed = Parsed { body, tokens, file };
    Ok(measure(&parsed))
}

/// Початки рядків за LF: лише їх рахує `proc-macro2`; одинокий CR рядка не завершує.
pub fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    starts
}

/// Чи починається токен на `span` із написаного коментаря (`//` чи `/*`): так виглядає синтетичний
/// `#[doc = "…"]`, який `proc-macro2` будує з документаційного коментаря. Колонка символьна.
pub fn is_doc_comment(body: &str, starts: &[usize], span: Span) -> bool {
    let start = span.start();
    let Some(&line_start) = starts.get(start.line.wrapping_sub(1)) else {
        return false;
    };
    let rest = &body[line_start..];
    let at = rest
        .char_indices()
        .nth(start.column)
        .map_or(rest.len(), |(i, _)| i);
    let rest = &rest[at..];
    rest.starts_with("//") || rest.starts_with("/*")
}

struct SpanRelease;

impl Drop for SpanRelease {
    fn drop(&mut self) {
        proc_macro2::extra::invalidate_current_thread_spans();
    }
}

/// Відтворює підготовку `syn::parse_file` 3.0.10: BOM, shebang (LF лишається у зрізі).
fn split_header(text: &str) -> (&str, Option<&str>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if let Some(after) = text.strip_prefix("#!")
        && !skip_trivia(after).starts_with('[')
    {
        return match text.find('\n') {
            Some(i) => (&text[i..], Some(&text[..i])),
            None => ("", Some(text)),
        };
    }
    (text, None)
}

/// Пропуск пробілів і звичайних коментарів, як `syn::whitespace::skip` (він непублічний).
fn skip_trivia(mut s: &str) -> &str {
    'skip: while !s.is_empty() {
        let byte = s.as_bytes()[0];
        if byte == b'/' {
            if s.starts_with("//")
                && (!s.starts_with("///") || s.starts_with("////"))
                && !s.starts_with("//!")
            {
                match s.find('\n') {
                    Some(i) => {
                        s = &s[i + 1..];
                        continue;
                    }
                    None => return "",
                }
            } else if s.starts_with("/**/") {
                s = &s[4..];
                continue;
            } else if s.starts_with("/*")
                && (!s.starts_with("/**") || s.starts_with("/***"))
                && !s.starts_with("/*!")
            {
                let bytes = s.as_bytes();
                let mut depth = 0;
                let mut i = 0;
                while i < bytes.len() - 1 {
                    if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 1;
                    } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        depth -= 1;
                        if depth == 0 {
                            s = &s[i + 2..];
                            continue 'skip;
                        }
                        i += 1;
                    }
                    i += 1;
                }
                return s;
            }
        }
        match byte {
            b' ' | 0x09..=0x0D => {
                s = &s[1..];
                continue;
            }
            b if b <= 0x7F => {}
            _ => {
                let ch = s.chars().next().expect("непорожній рядок");
                if ch.is_whitespace() || ch == '\u{200e}' || ch == '\u{200f}' {
                    s = &s[ch.len_utf8()..];
                    continue;
                }
            }
        }
        return s;
    }
    s
}

struct Frame {
    iter: proc_macro2::token_stream::IntoIter,
    /// Крапка з комою завершує відрізок лише в корені та у фігурній групі.
    splits: bool,
    sum: u64,
    child_max: u64,
    best: u64,
}

impl Frame {
    fn new(stream: TokenStream, splits: bool) -> Self {
        Frame {
            iter: stream.into_iter(),
            splits,
            sum: 0,
            child_max: 0,
            best: 0,
        }
    }

    fn end_segment(&mut self) {
        self.best = self.best.max(self.sum.saturating_add(self.child_max));
        self.sum = 0;
        self.child_max = 0;
    }
}

/// Оцінка потоку: найбільша вага його відрізків. Вага відрізка — сума безпосередніх токенів плюс
/// найбільша оцінка дочірньої групи.
pub fn cost(stream: &TokenStream) -> u64 {
    let mut stack = vec![Frame::new(stream.clone(), true)];
    loop {
        let top = stack.last_mut().expect("корінь у стеку");
        match top.iter.next() {
            Some(TokenTree::Group(group)) => {
                top.sum = top.sum.saturating_add(2);
                let splits = group.delimiter() == Delimiter::Brace;
                stack.push(Frame::new(group.stream(), splits));
            }
            Some(TokenTree::Punct(p)) => {
                top.sum = top.sum.saturating_add(1);
                if top.splits && p.as_char() == ';' {
                    top.end_segment();
                }
            }
            Some(TokenTree::Ident(_)) => top.sum = top.sum.saturating_add(1),
            Some(TokenTree::Literal(lit)) => {
                let mut weight = 1u64;
                let text = lit.to_string();
                if text.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                    weight += text.bytes().filter(|&b| b == b'.').count() as u64;
                }
                top.sum = top.sum.saturating_add(weight);
            }
            None => {
                top.end_segment();
                let done = stack.pop().expect("кадр").best;
                match stack.last_mut() {
                    Some(parent) => parent.child_max = parent.child_max.max(done),
                    None => return done,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost_of(src: &str) -> u64 {
        on_worker(|| cost(&src.parse().unwrap())).unwrap()
    }

    fn admit(src: &str) -> Result<(), ScoreError> {
        on_worker(|| with_file(src.as_bytes(), |_| ())).unwrap()
    }

    /// `fn f(){ let a = [0, …, 0,]; }` має оцінку `12 + 2k`; кожен `0.5` додає 1.
    fn array_file(k: usize, floats: usize) -> String {
        let items: String = (0..k)
            .map(|i| if i < floats { "0.5," } else { "0," })
            .collect();
        format!("fn f(){{ let a = [{items}]; }}")
    }

    #[test]
    fn weights_of_tokens_and_groups() {
        assert_eq!(cost_of(""), 0);
        assert_eq!(cost_of("a b + 1"), 4);
        assert_eq!(cost_of("()"), 2);
        assert_eq!(cost_of("f(a, b)"), 6);
        // Крапки ASCII доплачуються лише для літерала, що починається з цифри.
        assert_eq!(cost_of("1.5"), 2);
        assert_eq!(cost_of("t.0.1"), 1 + 1 + 2);
        assert_eq!(cost_of("\"a.b\""), 1);
    }

    #[test]
    fn segments_end_only_on_semicolon_in_root_and_braces() {
        // Корінь: `;` входить до ваги відрізка, максимум береться між відрізками.
        assert_eq!(cost_of("a b c; d;"), 4);
        // Фігурна група ділиться так само, кругла й квадратна — ні.
        assert_eq!(cost_of("{ a a a; b b; }"), 6);
        assert_eq!(cost_of("(a a a; b b;)"), 9);
        assert_eq!(cost_of("[a; 3]"), 2 + 3);
        // Кома, `=>`, кутові дужки й риски відрізка не завершують.
        assert_eq!(cost_of("{ a, b => c < d > | e | }"), 2 + 12);
    }

    #[test]
    fn segment_adds_largest_child_group() {
        assert_eq!(cost_of("a (x y z) (x) b"), 2 + 2 + 3 + 2);
        // Продовження після групи платить разом із нею: два виклики в одному відрізку.
        assert_eq!(cost_of("a(x).b(y z).c()"), 13);
        assert_eq!(cost_of("{ a(x) }"), 6);
    }

    #[test]
    fn many_statements_stay_cheap_but_wide_array_does_not() {
        let lets = "let a = 1;".repeat(20_000);
        assert_eq!(cost_of(&format!("fn f(){{ {lets} }}")), 11);
        let zeros = "0,".repeat(400);
        assert_eq!(cost_of(&format!("fn f(){{ let a = [{zeros}]; }}")), 812);
    }

    #[test]
    fn limit_is_inclusive() {
        assert_eq!(cost_of(&array_file(345, 1)), 703);
        assert_eq!(cost_of(&array_file(346, 0)), 704);
        assert_eq!(cost_of(&array_file(346, 1)), 705);
        assert_eq!(admit(&array_file(345, 1)), Ok(()));
        assert_eq!(admit(&array_file(346, 0)), Ok(()));
        assert_eq!(admit(&array_file(346, 1)), Err(ScoreError::NestingLimit));
    }

    #[test]
    fn consecutive_calls_and_indexes_cross_the_limit() {
        // `fn f(){ x()…(); }` коштує `8 + 2n`, `x[0]…[0]` — `9 + 2n`.
        let calls = |n: usize| format!("fn f(){{ x{}; }}", "()".repeat(n));
        assert_eq!((cost_of(&calls(347)), cost_of(&calls(348))), (702, 704));
        assert_eq!(admit(&calls(348)), Ok(()));
        assert_eq!(admit(&calls(349)), Err(ScoreError::NestingLimit));
        let idx = |n: usize| format!("fn f(){{ x{}; }}", "[0]".repeat(n));
        assert_eq!((cost_of(&idx(347)), cost_of(&idx(348))), (703, 705));
        assert_eq!(admit(&idx(347)), Ok(()));
        assert_eq!(admit(&idx(348)), Err(ScoreError::NestingLimit));
    }

    #[test]
    fn nesting_is_charged_by_group_depth() {
        let nested = |n: usize| format!("fn f(){{ {}0{}; }}", "(".repeat(n), ")".repeat(n));
        assert_eq!(cost_of(&nested(100)), 208);
        assert_eq!(admit(&nested(100)), Ok(()));
        assert_eq!(admit(&nested(500)), Err(ScoreError::NestingLimit));
        let mixed = format!("fn f(){{ {}x{}; }}", "([{".repeat(30), "}])".repeat(30));
        assert_eq!(admit(&mixed), Ok(()));
        let refs = format!("fn f(_: {}u8) {{}}", "&".repeat(600));
        assert_eq!(admit(&refs), Ok(()));
        let args = format!("type T = {}u8{};", "A<u8, ".repeat(90), ">".repeat(90));
        assert_eq!(admit(&args), Ok(()));
        let mac = format!("m!{}x{};", "(".repeat(400), ")".repeat(400));
        assert_eq!(admit(&mac), Err(ScoreError::NestingLimit));
    }

    #[test]
    fn error_order_is_utf8_lexer_limit_grammar() {
        assert_eq!(
            on_worker(|| with_file(b"fn f() {}\n\xff", |_| ()).map(|_| ())).unwrap(),
            Err(ScoreError::InvalidUtf8)
        );
        assert_eq!(admit("fn f( \"unterminated"), Err(ScoreError::Syntax));
        // Надмірний і водночас синтаксично помилковий файл дістає `nesting-limit`.
        let wide = "a ".repeat(705);
        assert_eq!(admit(&wide), Err(ScoreError::NestingLimit));
        assert_eq!(admit(&"a ".repeat(704)), Err(ScoreError::Syntax));
        // Допущений файл із пізньою помилкою граматики.
        let deep = format!(
            "fn f(){{ {}x{}; }}\nfn g() {{ let x = (1 +); }}",
            "(".repeat(60),
            ")".repeat(60)
        );
        assert_eq!(admit(&deep), Err(ScoreError::Syntax));
    }

    #[test]
    fn header_follows_syn() {
        let body = |t: &str| split_header(t).0.to_string();
        assert_eq!(body("\u{feff}fn f() {}"), "fn f() {}");
        assert_eq!(body("\u{feff}\u{feff}x"), "\u{feff}x");
        assert_eq!(
            split_header("#!/usr/bin/env x\nfn f() {}"),
            ("\nfn f() {}", Some("#!/usr/bin/env x"))
        );
        assert_eq!(split_header("#!x"), ("", Some("#!x")));
        for attr in [
            "#![a]",
            "#! [a]",
            "#!/* c */[a]",
            "#!/* a /* b */ c */[a]",
            "#!// c\n[a]",
            "#!\u{200e}\u{200f}[a]",
            "#!\n[a]",
        ] {
            assert_eq!(split_header(attr), (attr, None), "{attr:?}");
        }
        // Документаційний коментар значущий: після нього `[` не йде.
        for shebang in [
            "#!/// d\n[a]",
            "#!//! d\n[a]",
            "#!/** d */[a]",
            "#!/*! d */[a]",
            "#!/* open [a]",
        ] {
            assert!(split_header(shebang).1.is_some(), "{shebang:?}");
        }
    }
}
