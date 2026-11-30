/// The key of a set of entries a suggestion would merge (or rename): their uids,
/// sorted, joined by '+'.
pub fn skip_key<'a>(uids: impl IntoIterator<Item = &'a str>) -> String {
    let mut v: Vec<&str> = uids.into_iter().collect();
    v.sort_unstable();
    v.dedup();
    v.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_the_sorted_unique_uids() {
        assert_eq!(skip_key(["b", "a", "b"]), "a+b");
        assert_eq!(skip_key(["x"]), "x");
    }
}
