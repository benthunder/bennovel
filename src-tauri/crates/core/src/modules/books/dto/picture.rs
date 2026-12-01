/// A picture's bytes and type.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_by_content() {
        let p = Picture {
            mime: "image/png".into(),
            bytes: vec![1],
        };
        assert_eq!(p.clone(), p);
    }
}
