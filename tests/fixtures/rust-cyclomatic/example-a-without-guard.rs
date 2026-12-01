fn f(a: Option<u8>, v: &[u8]) -> Result<u8, E> {
    let Some(x) = a else { return Ok(0) };
    for i in v {
        if *i > x && *i < 9 || x == 0 {
            continue;
        }
    }
    let y = g()?;
    match y { 0 => Ok(1), n => Ok(n), _ => Ok(0) }
}
