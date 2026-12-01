use std::path::PathBuf;

/// The folder tests put their files in.
pub fn test_dir() -> PathBuf {
    std::env::temp_dir().join("bennovel-tests")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_under_the_temp_folder() {
        assert!(test_dir().starts_with(std::env::temp_dir()));
    }
}
