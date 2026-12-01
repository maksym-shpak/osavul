fn f() {
    const fn g2<T: [const] Bound<{ use p::q; 1 }>>() {} let v2 = g(a, b, c, d);
    use std::io::{self, Read}; let v3 = g(a, b, c, d);
    #[allow(unused)] use c::d as e; let v4 = g(a, b, c, d);
    #[macro_use] extern crate alloc as al; let v5 = g(a, b, c, d);
    let c6 = || { use p::q; 1 }; let v6 = g(a, b, c, d);
    let t7: [u8; { use p::Q; 2 }] = [0; 2]; let v7 = g(a, b, c, d);
    let i8 = { use p::q; 1 } + { use r; 2 }; let v8 = g(a, b, c, d);
    mod m9 { use p::q; pub fn h() {} } let v9 = g(a, b, c, d);
    become { use p::q; g(1) }; let v10 = g(a, b, c, d);
    let v11 = g(a, b, c, d);
}