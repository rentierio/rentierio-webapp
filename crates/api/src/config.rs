//! Typed application configuration.
//!
//! This module is the single place where environment variables are read,
//! parsed, and validated. Nothing outside this module should read `std::env`
//! directly — keeping environment-specific decisions centralized here means
//! the rest of the codebase never needs `if production` checks scattered
//! around it.
//!
//! Configuration precedence, highest to lowest:
//! 1. Environment variables already present in the process environment.
//! 2. Values from the `.env.<environment>` file matching `APP_ENV`, loaded
//!    via `dotenvy` (which never overrides a variable that is already set).
//! 3. Safe code defaults, and only for a handful of non-sensitive fields in
//!    `development`. Staging and production never get defaults: every
//!    variable must be supplied explicitly by the deployment environment.
//!
//! `DATABASE_URL` never has a default in any environment, since even a
//! "development-only" default would mean hardcoding a credential in source.

use std::env;
use std::fmt;
use std::str::FromStr;

use url::Url;

/// The canonical application runtime environment.
///
/// This is deliberately distinct from the Taskfile's short `ENV` values
/// (`dev`/`staging`/`prod`) — `APP_ENV` is what the Rust application itself
/// understands, and it is never inferred from anything other than the
/// `APP_ENV` environment variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Staging,
    Production,
}

impl AppEnv {
    pub fn as_str(self) -> &'static str {
        match self {
            AppEnv::Development => "development",
            AppEnv::Staging => "staging",
            AppEnv::Production => "production",
        }
    }

    fn is_development(self) -> bool {
        matches!(self, AppEnv::Development)
    }

    /// The `.env.<environment>` file this environment loads as an optional
    /// convenience. Ignored by Git; see `.gitignore`.
    fn dotenv_filename(self) -> &'static str {
        match self {
            AppEnv::Development => ".env.development",
            AppEnv::Staging => ".env.staging",
            AppEnv::Production => ".env.production",
        }
    }
}

impl fmt::Display for AppEnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AppEnv {
    type Err = ConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "development" => Ok(AppEnv::Development),
            "staging" => Ok(AppEnv::Staging),
            "production" => Ok(AppEnv::Production),
            other => Err(ConfigError::InvalidValue {
                variable: "APP_ENV",
                reason: format!(
                    "unsupported value \"{other}\"; supported values are development, staging, production"
                ),
            }),
        }
    }
}

/// A configuration error identifies the offending variable by name only —
/// never its value, since that value may be `DATABASE_URL` or another
/// variable carrying sensitive data.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing required environment variable {variable}")]
    Missing { variable: &'static str },
    #[error("invalid value for {variable}: {reason}")]
    InvalidValue {
        variable: &'static str,
        reason: String,
    },
}

/// Fully validated application configuration.
///
/// `Debug` is implemented by hand so `DATABASE_URL` is never accidentally
/// logged in full (e.g. via `tracing::debug!(?config)`).
#[derive(Clone)]
pub struct Config {
    pub app_env: AppEnv,
    pub public_app_url: Url,
    pub http_host: String,
    pub http_port: u16,
    pub database_url: String,
    pub rust_log: String,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_from: String,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("app_env", &self.app_env)
            .field("public_app_url", &self.public_app_url.as_str())
            .field("http_host", &self.http_host)
            .field("http_port", &self.http_port)
            .field("database_url", &"<redacted>")
            .field("rust_log", &self.rust_log)
            .field("smtp_host", &self.smtp_host)
            .field("smtp_port", &self.smtp_port)
            .field("smtp_from", &self.smtp_from)
            .finish()
    }
}

impl Config {
    /// Load configuration from the process environment, applying the
    /// precedence described in this module's documentation.
    ///
    /// `APP_ENV` itself must always come from the process environment: it
    /// is what determines which dotenv file (if any) gets loaded, so it
    /// cannot itself come from that file.
    pub fn load() -> Result<Self, ConfigError> {
        let app_env = read_required("APP_ENV")?.parse::<AppEnv>()?;

        match dotenvy::from_filename(app_env.dotenv_filename()) {
            Ok(_) => {}
            // Missing file is fine: the file is an optional convenience,
            // never a requirement (staging/production get real environment
            // variables from the deployment infrastructure).
            Err(err) if err.not_found() => {}
            // Deliberately not `err.to_string()`: a malformed line error
            // (`dotenvy::Error::LineParse`) embeds the raw offending line,
            // which may be the line defining DATABASE_URL or another
            // sensitive variable.
            Err(_) => {
                return Err(ConfigError::InvalidValue {
                    variable: "dotenv",
                    reason: format!(
                        "failed to parse {}; check its syntax (KEY=value per line)",
                        app_env.dotenv_filename()
                    ),
                });
            }
        }

        let public_app_url = parse_url(
            "PUBLIC_APP_URL",
            &required_or_dev_default("PUBLIC_APP_URL", app_env, Some("http://localhost:3000"))?,
        )?;

        let http_host = required_or_dev_default("HTTP_HOST", app_env, Some("127.0.0.1"))?;
        let http_port = parse_port(
            "HTTP_PORT",
            &required_or_dev_default("HTTP_PORT", app_env, Some("8080"))?,
        )?;

        // Never defaulted in any environment: a default would mean baking a
        // credential into source, even a "development-only" one.
        let database_url = required_or_dev_default("DATABASE_URL", app_env, None)?;

        let rust_log =
            required_or_dev_default("RUST_LOG", app_env, Some("debug,tower_http=info,sqlx=warn"))?;

        let smtp_host = required_or_dev_default("SMTP_HOST", app_env, Some("127.0.0.1"))?;
        let smtp_port = parse_port(
            "SMTP_PORT",
            &required_or_dev_default("SMTP_PORT", app_env, Some("1025"))?,
        )?;
        let smtp_from = validate_email(
            "SMTP_FROM",
            &required_or_dev_default("SMTP_FROM", app_env, Some("tenant-app@localhost"))?,
        )?;

        Ok(Config {
            app_env,
            public_app_url,
            http_host,
            http_port,
            database_url,
            rust_log,
            smtp_host,
            smtp_port,
            smtp_from,
        })
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.http_host, self.http_port)
    }
}

fn read_required(variable: &'static str) -> Result<String, ConfigError> {
    match env::var(variable) {
        Ok(value) if !value.is_empty() => Ok(value),
        _ => Err(ConfigError::Missing { variable }),
    }
}

/// Read a variable from the environment, falling back to `default` only in
/// `development`. Staging and production must always supply the variable
/// explicitly.
fn required_or_dev_default(
    variable: &'static str,
    app_env: AppEnv,
    default: Option<&str>,
) -> Result<String, ConfigError> {
    match env::var(variable) {
        Ok(value) if !value.is_empty() => Ok(value),
        _ => match default {
            Some(value) if app_env.is_development() => Ok(value.to_string()),
            _ => Err(ConfigError::Missing { variable }),
        },
    }
}

fn parse_port(variable: &'static str, raw: &str) -> Result<u16, ConfigError> {
    raw.parse::<u16>().map_err(|_| ConfigError::InvalidValue {
        variable,
        reason: "must be a valid port number (0-65535)".to_string(),
    })
}

fn parse_url(variable: &'static str, raw: &str) -> Result<Url, ConfigError> {
    Url::parse(raw).map_err(|err| ConfigError::InvalidValue {
        variable,
        reason: format!("must be a valid URL: {err}"),
    })
}

/// A pragmatic (not full RFC 5322) email check: exactly one `@`, a non-empty
/// local part, and a non-empty domain part. Deliberately permissive about
/// the domain so single-label development hosts (e.g. `localhost`) pass.
fn validate_email(variable: &'static str, raw: &str) -> Result<String, ConfigError> {
    let mut parts = raw.split('@');
    let domain = match (parts.next(), parts.next(), parts.next()) {
        (Some(local), Some(domain), None) if !local.is_empty() && !domain.is_empty() => domain,
        _ => {
            return Err(ConfigError::InvalidValue {
                variable,
                reason: "must be a valid email address".to_string(),
            })
        }
    };

    if domain.starts_with('.') || domain.ends_with('.') || domain.contains(char::is_whitespace) {
        return Err(ConfigError::InvalidValue {
            variable,
            reason: "must be a valid email address".to_string(),
        });
    }

    Ok(raw.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_env_parses_supported_values() {
        assert_eq!(
            "development".parse::<AppEnv>().unwrap(),
            AppEnv::Development
        );
        assert_eq!("staging".parse::<AppEnv>().unwrap(), AppEnv::Staging);
        assert_eq!("production".parse::<AppEnv>().unwrap(), AppEnv::Production);
    }

    #[test]
    fn app_env_rejects_unsupported_values() {
        for bad in ["development ", "Production", "prod", "dev", "test", ""] {
            assert!(
                bad.parse::<AppEnv>().is_err(),
                "expected {bad:?} to be rejected"
            );
        }
    }

    #[test]
    fn parse_port_rejects_non_numeric_values() {
        assert!(parse_port("HTTP_PORT", "not-a-port").is_err());
        assert!(parse_port("HTTP_PORT", "8080").is_ok());
        assert!(parse_port("HTTP_PORT", "70000").is_err());
    }

    #[test]
    fn parse_url_rejects_malformed_urls() {
        assert!(parse_url("PUBLIC_APP_URL", "not a url").is_err());
        assert!(parse_url("PUBLIC_APP_URL", "https://example.com").is_ok());
    }

    #[test]
    fn validate_email_accepts_practical_addresses() {
        assert!(validate_email("SMTP_FROM", "tenant-app@localhost").is_ok());
        assert!(validate_email("SMTP_FROM", "no-reply@example.com").is_ok());
    }

    #[test]
    fn validate_email_rejects_malformed_addresses() {
        for bad in [
            "missing-at-sign",
            "@example.com",
            "user@",
            "user@ example.com",
            "a@b@c",
        ] {
            assert!(
                validate_email("SMTP_FROM", bad).is_err(),
                "expected {bad:?} to be rejected"
            );
        }
    }

    #[test]
    fn required_or_dev_default_only_defaults_in_development() {
        assert!(required_or_dev_default("X", AppEnv::Development, Some("d")).is_ok());
        assert!(required_or_dev_default("X", AppEnv::Staging, Some("d")).is_err());
        assert!(required_or_dev_default("X", AppEnv::Production, Some("d")).is_err());
    }

    #[test]
    fn config_error_display_never_contains_a_value_placeholder() {
        let err = ConfigError::Missing {
            variable: "DATABASE_URL",
        };
        let message = err.to_string();
        assert!(message.contains("DATABASE_URL"));
        assert!(!message.contains("postgres://"));
    }

    /// Regression guard: a malformed dotenv line's `dotenvy::Error` embeds
    /// the raw offending line (which could be a `DATABASE_URL=...` line) in
    /// its `Display` output. `Config::load` must never forward that
    /// `Display` output into a `ConfigError` — see the (non-)use of
    /// `err.to_string()` around the `dotenvy::from_filename` call.
    #[test]
    fn dotenv_line_parse_errors_embed_the_raw_line_and_must_not_be_forwarded() {
        let dir = std::env::temp_dir().join(format!("config-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env.malformed");
        std::fs::write(&path, "DATABASE_URL=\"unterminated\n").unwrap();

        let err = dotenvy::from_filename(&path).unwrap_err();
        assert!(!err.not_found());
        assert!(
            err.to_string().contains("unterminated"),
            "expected dotenvy's Display to embed the raw line, proving \
             Config::load must not forward it verbatim"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
