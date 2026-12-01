fn f() {
    m!(pad, alpha, beta, gamma, "u", ü :: u -> w);
    m!("zz", r#"y"#, b"xx", br#"w"#, c"vv", cr#"u"#, 'q', b'p', 'o'sfx, "n"sfx);
    m!(1, 0x1F, 1_000, 2.5e3, 7u8, 1.0f32, 0b1, 0o7);
    m!(fn, r#match, r#type, loop, LITERAL, self, Self, crate, x1);
    m!(a :: b -> c => d == e != f <= g >= h && i || j);
    m!(a += 1, a -= 1, a *= 1, a /= 1, a %= 1, a ^= 1, a &= 1, a |= 1, a <<= 1, a >>= 1);
    m!(0 .. 1, 0 ..= 1, 0 ... 1, a << 1, a >> 1, a <- b);
    m!(Vec<Vec<u8>>, &'a x, 'outer: loop, 'a);
    m!(f(), g[], h{}, ([{}]), x);
    omega + psi * chi - phi / upsilon % tau | sigma & rho ^ "tail"
}