// Фрагменти: рядок `//@ <ім'я>` починає фрагмент, що триває до наступного маркера. Номери рядків у
// `expected.tsv` рахуються в межах фрагмента, від рядка після маркера.

//@ simple
fn f(a: u8) -> u8 {
    let b = a;
    b + 1;
    b
}

//@ multiline
fn f() {
    let a = foo(
        1,
        2,
    );
    let b = 1; let c = 2;
    bar()
        .baz();
}

//@ attributes
fn f() {
    #[allow(unused)]
    let a = 1;
    #[allow(unused_must_use)]
    g();
    /// doc
    #[allow(unused)]
    let b = 2;
}

//@ group
fn f() {
    (
        1 + 2
    );
    ((a))
        + 1;
}

//@ macro-statements
fn f() {
    println!("a");
    vec![
        1,
    ];
    foo::bar!{ x }
    dbg!(1)
}

//@ macro-body
fn f() {
    m! {
        let x = 1;
        y;
    }
}

//@ empty-semicolon
fn f() {
    ;
    let a = 1;
    ;
}

//@ nested-blocks
fn f(a: bool) {
    if a {
        g();
    } else {
        h();
    }
    for i in 0..1 {
        k(i);
    }
    while a {
        a = false;
    }
    loop {
        break;
    }
    unsafe {
        z();
    }
    let c = || {
        w();
    };
    {
        inner();
    }
}

//@ match-arms
fn f(a: u8) -> u8 {
    match a {
        0 => 1,
        1 => foo(),
        2 => {
            bar();
            2
        }
        _ => if a > 1 { 3 } else { 4 },
    }
}

//@ closures
fn f() {
    let a = |x| x + 1;
    g(|y| y * 2, |z| {
        z
    });
}

//@ items-inside-function
fn f() {
    fn inner() {
        let a = 1;
    }
    struct S;
    use std::fmt;
    const C: u8 = 1;
    static D: u8 = { 2 };
    macro_rules! m {
        () => { let q = 1; };
    }
    impl S {
        fn m(&self) {
            self.go();
        }
    }
    done()
}

//@ top-level-items
const A: u8 = { let x = 1; x };
struct S;
impl S {
    fn g() {
        run();
    }
}
trait T {
    fn d() {
        go()
    }
}

//@ cfg-is-not-evaluated
#[cfg(test)]
mod tests {
    #[test]
    fn t() {
        check();
    }
}
fn f() {
    #[cfg(unix)]
    let a = 1;
    #[cfg(not(unix))]
    {
        other();
    }
}

//@ type-positions
fn f() {
    let a: [u8; {
        let n = 1;
        n
    }] = [0; 1];
    let b = g::<[u8; 2]>();
}

//@ let-else-and-tail
fn f(o: Option<u8>) {
    let Some(a) = o else {
        return;
    };
    let b = if a > 1 {
        1
    } else {
        2
    };
    done!()
}

//@ attributed-ranges
fn a() -> std::ops::Range<u8> {
    #[allow(unused)]
    0..1
}
fn b() -> std::ops::Range<u8> {
    #[allow(unused)]
    2..3
}
