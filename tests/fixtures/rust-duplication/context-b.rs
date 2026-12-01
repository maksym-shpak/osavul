fn f() {
    let v2 = g(a, b, c, d);
    macro_rules! r3 { ($x:expr) => { $x+1 }; } /* c */ let v3 = g(a, b, c, d);
    #[cfg(feature = "y")] let c4 = 1; let v4 = g(a, b, c, d);
    #[cfg(test)] mod tests5 { fn t() {} } let v5 = g(a, b, c, d);
    #[test] fn t6() { assert!(a == b); } let v6 = g(a, b, c, d);
    fn g7<'a>() -> impl Tr + use<'a> {} let v7 = g(a, b, c, d);
    m8!(use a::b; extern crate z;); let v8 = g(a, b, c, d);
    #[derive(Debug)] struct S9; let v9 = g(a, b, c, d);
    #[cfg(any())] #[doc = { use std::fmt; "docs" }] fn g10() {} let v10 = g(a, b, c, d);
    let v11 = g(a, b, c, d);
}