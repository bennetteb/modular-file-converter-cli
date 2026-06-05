// sha-256 helpers for verifying downloaded binaries

use sha2::{Digest, Sha256};

// hex digest of a finished hasher
pub fn hex(hasher: Sha256) -> String {
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

// case insensitive compare of two hex digests
pub fn matches(actual: &str, expected: &str) -> bool {
    actual.eq_ignore_ascii_case(expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_the_known_empty_string() {
        // sha256("") is a well known value
        let h = Sha256::new();
        assert_eq!(
            hex(h),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn matches_ignores_case() {
        assert!(matches("ABCDEF", "abcdef"));
        assert!(!matches("abcdef", "abcde0"));
    }
}
