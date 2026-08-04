//! A secret-wrapper type that prevents accidental logging.
//!
//! Wraps a `String` so `Debug` and `Display` never print the contained
//! value. [`SecretString::expose_secret`] is the only way to read the raw
//! value back out — every call site of that method is a deliberate,
//! greppable point where a secret leaves this wrapper (JWT signing/
//! verification, SMTP authentication). Config already hand-redacts
//! `DATABASE_URL` in its own `Debug` impl; this type does the same thing
//! generically for values that also flow into other subsystems (the JWT
//! encoder, the SMTP client) where a hand-written redaction at every use
//! site would be easy to forget.

use std::fmt;

#[derive(Clone)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: String) -> Self {
        SecretString(value)
    }

    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString(<redacted>)")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_and_display_never_expose_the_value() {
        let secret = SecretString::new("super-secret-value".to_string());
        assert!(!format!("{secret:?}").contains("super-secret-value"));
        assert!(!format!("{secret}").contains("super-secret-value"));
    }

    #[test]
    fn expose_secret_returns_the_original_value() {
        let secret = SecretString::new("super-secret-value".to_string());
        assert_eq!(secret.expose_secret(), "super-secret-value");
    }
}
