//! Constant-time comparison for high-entropy token hashes.
//!
//! Used wherever a secret's hash is compared against a stored value in
//! application code (refresh-token rotation) so the comparison's timing
//! does not leak how many leading bytes matched. Framework-free and
//! dependency-free on purpose — this is a handful of lines, not worth
//! pulling in a crate like `subtle` for.

/// Compares two byte slices in constant time with respect to their
/// contents (not their length: a length mismatch returns `false`
/// immediately, since token hashes compared here are always
/// fixed-length SHA-256 digests and a length mismatch already means
/// "unrelated value", not a case worth hiding the timing of).
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_slices_are_equal() {
        assert!(constant_time_eq(b"same-value", b"same-value"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn different_slices_are_not_equal() {
        assert!(!constant_time_eq(b"same-value", b"other-value"));
        assert!(!constant_time_eq(b"abc", b"abd"));
    }

    #[test]
    fn different_lengths_are_not_equal() {
        assert!(!constant_time_eq(b"short", b"much-longer-value"));
        assert!(!constant_time_eq(b"", b"x"));
    }
}
