fn f(v: &[bool]) {
    if true {
        v.iter().map(|x| if *x { 1 } else { 2 });
    }
}
