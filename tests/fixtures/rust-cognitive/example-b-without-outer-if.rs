fn f(v: &[bool]) {
    v.iter().map(|x| if *x { 1 } else { 2 });
}
