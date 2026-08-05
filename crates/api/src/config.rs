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
use std::net::IpAddr;
use std::str::FromStr;

use url::Url;

use crate::secret::SecretString;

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
            // Deliberately not interpolated: a misconfigured deployment
            // manifest can swap variables, so APP_ENV could end up holding
            // something like a connection string. Never echo a variable's
            // value back in an error, even a variable that is not itself
            // supposed to be sensitive.
            _ => Err(ConfigError::InvalidValue {
                variable: "APP_ENV",
                reason: "unsupported value; supported values are development, staging, production"
                    .to_string(),
            }),
        }
    }
}

/// How the SMTP client secures its connection to the mail relay.
///
/// Typed rather than a free-form string so a typo (`"strattls"`) fails
/// startup clearly instead of silently falling back to no encryption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpTlsMode {
    /// No TLS at all. Only appropriate for a local, unauthenticated relay
    /// like Mailpit in development.
    None,
    /// Plain connection upgraded to TLS via the SMTP `STARTTLS` command.
    StartTls,
    /// TLS from the first byte (implicit TLS, typically port 465).
    Tls,
}

impl SmtpTlsMode {
    fn as_str(self) -> &'static str {
        match self {
            SmtpTlsMode::None => "none",
            SmtpTlsMode::StartTls => "starttls",
            SmtpTlsMode::Tls => "tls",
        }
    }
}

impl fmt::Display for SmtpTlsMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SmtpTlsMode {
    type Err = ConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "none" => Ok(SmtpTlsMode::None),
            "starttls" => Ok(SmtpTlsMode::StartTls),
            "tls" => Ok(SmtpTlsMode::Tls),
            _ => Err(ConfigError::InvalidValue {
                variable: "SMTP_TLS_MODE",
                reason: "unsupported value; supported values are none, starttls, tls".to_string(),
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
    pub http_host: IpAddr,
    pub http_port: u16,
    pub database_url: String,
    pub rust_log: String,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_from: String,
    pub smtp_username: Option<String>,
    pub smtp_password: Option<SecretString>,
    pub smtp_tls_mode: SmtpTlsMode,

    pub auth_jwt_signing_key: SecretString,
    pub auth_jwt_issuer: String,
    pub auth_jwt_audience: String,
    pub auth_access_token_ttl_seconds: u64,
    pub auth_magic_link_ttl_seconds: u64,
    pub auth_magic_link_cooldown_seconds: u64,
    pub auth_refresh_session_ttl_days: u64,
    pub auth_refresh_cookie_name: String,
    pub auth_cookie_secure: bool,
    pub auth_cookie_domain: Option<String>,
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
            .field("smtp_username", &self.smtp_username)
            .field("smtp_password", &self.smtp_password)
            .field("smtp_tls_mode", &self.smtp_tls_mode)
            .field("auth_jwt_signing_key", &self.auth_jwt_signing_key)
            .field("auth_jwt_issuer", &self.auth_jwt_issuer)
            .field("auth_jwt_audience", &self.auth_jwt_audience)
            .field(
                "auth_access_token_ttl_seconds",
                &self.auth_access_token_ttl_seconds,
            )
            .field(
                "auth_magic_link_ttl_seconds",
                &self.auth_magic_link_ttl_seconds,
            )
            .field(
                "auth_magic_link_cooldown_seconds",
                &self.auth_magic_link_cooldown_seconds,
            )
            .field(
                "auth_refresh_session_ttl_days",
                &self.auth_refresh_session_ttl_days,
            )
            .field("auth_refresh_cookie_name", &self.auth_refresh_cookie_name)
            .field("auth_cookie_secure", &self.auth_cookie_secure)
            .field("auth_cookie_domain", &self.auth_cookie_domain)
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

        // `from_path`, not `from_filename`: `from_filename` walks up through
        // every ancestor directory looking for the file, which could load a
        // stray `.env.production` left somewhere above the working
        // directory. `from_path` only ever looks at the exact given path.
        match dotenvy::from_path(app_env.dotenv_filename()) {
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

        let http_host = parse_ip(
            "HTTP_HOST",
            &required_or_dev_default("HTTP_HOST", app_env, Some("127.0.0.1"))?,
        )?;
        let http_port = parse_port(
            "HTTP_PORT",
            &required_or_dev_default("HTTP_PORT", app_env, Some("8080"))?,
        )?;

        // Never defaulted in any environment: a default would mean baking a
        // credential into source, even a "development-only" one.
        let database_url = required_or_dev_default("DATABASE_URL", app_env, None)?;

        let rust_log = validate_log_filter(
            "RUST_LOG",
            &required_or_dev_default("RUST_LOG", app_env, Some("debug,tower_http=info,sqlx=warn"))?,
        )?;

        let smtp_host = required_or_dev_default("SMTP_HOST", app_env, Some("127.0.0.1"))?;
        let smtp_port = parse_port(
            "SMTP_PORT",
            &required_or_dev_default("SMTP_PORT", app_env, Some("1025"))?,
        )?;
        let smtp_from = validate_email(
            "SMTP_FROM",
            &required_or_dev_default("SMTP_FROM", app_env, Some("tenant-app@localhost"))?,
        )?;

        // Development's Mailpit relay needs no authentication; staging and
        // production are expected to authenticate against a real relay, but
        // neither is a hard requirement of this type — only that, if
        // either credential is supplied, both must be.
        let smtp_username = optional_string("SMTP_USERNAME");
        let smtp_password = optional_string("SMTP_PASSWORD").map(SecretString::new);
        validate_smtp_credentials_paired(smtp_username.is_some(), smtp_password.is_some())?;

        let smtp_tls_mode = required_or_dev_default("SMTP_TLS_MODE", app_env, Some("none"))?
            .parse::<SmtpTlsMode>()?;
        // "none" only ever makes sense against a local, unauthenticated
        // relay like Mailpit — never against real traffic.
        if !app_env.is_development() && smtp_tls_mode == SmtpTlsMode::None {
            return Err(ConfigError::InvalidValue {
                variable: "SMTP_TLS_MODE",
                reason: "must be \"starttls\" or \"tls\" outside development".to_string(),
            });
        }

        // Never defaulted outside development: an HMAC signing key baked
        // into source would let anyone who reads this repository forge
        // access tokens for staging/production.
        let auth_jwt_signing_key = SecretString::new(required_or_dev_default(
            "AUTH_JWT_SIGNING_KEY",
            app_env,
            Some(DEV_JWT_SIGNING_KEY),
        )?);
        validate_jwt_signing_key_strength(&auth_jwt_signing_key, app_env)?;

        let auth_jwt_issuer =
            required_or_dev_default("AUTH_JWT_ISSUER", app_env, Some("rentierio-dev"))?;
        let auth_jwt_audience =
            required_or_dev_default("AUTH_JWT_AUDIENCE", app_env, Some("rentierio-app"))?;

        // Upper bounds are generous but finite, so a fat-fingered value
        // (or a stray extra digit) fails startup instead of quietly
        // producing a token/session lifetime measured in centuries — and
        // so days-to-seconds conversion later can never overflow u64.
        let auth_access_token_ttl_seconds = parse_u64_in_range(
            "AUTH_ACCESS_TOKEN_TTL_SECONDS",
            &required_or_dev_default("AUTH_ACCESS_TOKEN_TTL_SECONDS", app_env, Some("900"))?,
            1..=86_400,
        )?;
        let auth_magic_link_ttl_seconds = parse_u64_in_range(
            "AUTH_MAGIC_LINK_TTL_SECONDS",
            &required_or_dev_default("AUTH_MAGIC_LINK_TTL_SECONDS", app_env, Some("900"))?,
            1..=86_400,
        )?;
        let auth_magic_link_cooldown_seconds = parse_u64_in_range(
            "AUTH_MAGIC_LINK_COOLDOWN_SECONDS",
            &required_or_dev_default("AUTH_MAGIC_LINK_COOLDOWN_SECONDS", app_env, Some("60"))?,
            1..=3_600,
        )?;
        let auth_refresh_session_ttl_days = parse_u64_in_range(
            "AUTH_REFRESH_SESSION_TTL_DAYS",
            &required_or_dev_default("AUTH_REFRESH_SESSION_TTL_DAYS", app_env, Some("60"))?,
            1..=365,
        )?;
        let auth_refresh_cookie_name = required_or_dev_default(
            "AUTH_REFRESH_COOKIE_NAME",
            app_env,
            Some("rentierio_refresh"),
        )?;

        let auth_cookie_secure = parse_bool(
            "AUTH_COOKIE_SECURE",
            &required_or_dev_default("AUTH_COOKIE_SECURE", app_env, Some("false"))?,
        )?;
        // A non-Secure cookie carrying a long-lived refresh token would be
        // sent over plain HTTP anywhere outside a developer's own machine —
        // never allowed once real traffic is involved.
        if !app_env.is_development() && !auth_cookie_secure {
            return Err(ConfigError::InvalidValue {
                variable: "AUTH_COOKIE_SECURE",
                reason: "must be true outside development".to_string(),
            });
        }

        // No default in any environment, but also never required: omitting
        // it produces a host-only cookie, which is a safe and often
        // preferable choice, not a misconfiguration.
        let auth_cookie_domain = optional_string("AUTH_COOKIE_DOMAIN");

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
            smtp_username,
            smtp_password,
            smtp_tls_mode,
            auth_jwt_signing_key,
            auth_jwt_issuer,
            auth_jwt_audience,
            auth_access_token_ttl_seconds,
            auth_magic_link_ttl_seconds,
            auth_magic_link_cooldown_seconds,
            auth_refresh_session_ttl_days,
            auth_refresh_cookie_name,
            auth_cookie_secure,
            auth_cookie_domain,
        })
    }

    pub fn bind_addr(&self) -> std::net::SocketAddr {
        std::net::SocketAddr::new(self.http_host, self.http_port)
    }

    /// A fully-populated `Config` for tests, so a test that only cares
    /// about one or two fields doesn't have to restate all twenty-one.
    /// Override what a specific test needs via struct-update syntax:
    ///
    /// ```
    /// use api::config::Config;
    ///
    /// let config = Config { auth_cookie_secure: true, ..Config::test_default() };
    /// # let _ = config;
    /// ```
    ///
    /// Deliberately not gated behind `#[cfg(test)]` or a feature flag:
    /// `crates/api/tests/auth_flow.rs` is a separately-compiled
    /// integration test binary that links against this crate as an
    /// ordinary dependency, so a `#[cfg(test)]` item here would not be
    /// visible to it, and this project avoids adding a Cargo feature for
    /// one helper function (see CLAUDE.md on unnecessary dependencies/
    /// complexity). Every value below is a fixed, non-secret test
    /// fixture — shipping this in the real binary costs nothing beyond
    /// its own small size.
    pub fn test_default() -> Config {
        Config {
            app_env: AppEnv::Development,
            public_app_url: Url::parse("http://localhost:3000").unwrap(),
            http_host: "127.0.0.1".parse().unwrap(),
            http_port: 8080,
            // Deliberately unreachable (port 1): most tests that build a
            // `Config` never touch the database through it directly —
            // they either don't need a database at all, or build their
            // own `db::PgPool` and put it straight into `AppState`,
            // bypassing this field entirely. A test that actually needs
            // a *working* connection (e.g. `crates/api/tests/
            // auth_flow.rs`) overrides this with a real, reachable URL.
            database_url: "postgres://user:pass@127.0.0.1:1/db".to_string(),
            rust_log: "info".to_string(),
            smtp_host: "127.0.0.1".to_string(),
            // Matches compose.dev.yml's Mailpit SMTP port.
            smtp_port: 1025,
            smtp_from: "tenant-app@localhost".to_string(),
            smtp_username: None,
            smtp_password: None,
            smtp_tls_mode: SmtpTlsMode::None,
            auth_jwt_signing_key: SecretString::new(
                "test-signing-key-at-least-32-bytes-long".to_string(),
            ),
            auth_jwt_issuer: "rentierio-test".to_string(),
            auth_jwt_audience: "rentierio-test".to_string(),
            auth_access_token_ttl_seconds: 900,
            auth_magic_link_ttl_seconds: 900,
            auth_magic_link_cooldown_seconds: 60,
            auth_refresh_session_ttl_days: 60,
            auth_refresh_cookie_name: "rentierio_refresh".to_string(),
            auth_cookie_secure: false,
            auth_cookie_domain: None,
        }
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

/// A signing key this obviously fake is safe to commit: it only ever
/// applies in `development` (see `required_or_dev_default`), and anyone
/// running this application against real data must supply their own
/// `AUTH_JWT_SIGNING_KEY`.
const DEV_JWT_SIGNING_KEY: &str =
    "development-only-insecure-signing-key-do-not-use-in-staging-or-prod";

/// Minimum signing-key length, in bytes, treated as a (necessary, not
/// sufficient) proxy for HMAC key strength: 32 bytes gives at least 256
/// bits of key material if the key is itself high-entropy random data. This
/// does not verify the key's actual entropy — an operator could still pick
/// a low-entropy 32-byte string — only that it isn't trivially short.
const MIN_JWT_SIGNING_KEY_LEN: usize = 32;

fn validate_jwt_signing_key_strength(
    key: &SecretString,
    app_env: AppEnv,
) -> Result<(), ConfigError> {
    if key.expose_secret().len() < MIN_JWT_SIGNING_KEY_LEN {
        return Err(ConfigError::InvalidValue {
            variable: "AUTH_JWT_SIGNING_KEY",
            reason: format!("must be at least {MIN_JWT_SIGNING_KEY_LEN} bytes long (256 bits)"),
        });
    }
    // The dev key is public (committed in this file and in
    // .env.development.example) and long enough to pass the length check
    // above, so an operator who copies a `.env.development` file into
    // staging/production — or forgets to override the variable there —
    // would otherwise end up signing real tokens with a key anyone can
    // read from source control.
    if !app_env.is_development() && key.expose_secret() == DEV_JWT_SIGNING_KEY {
        return Err(ConfigError::InvalidValue {
            variable: "AUTH_JWT_SIGNING_KEY",
            reason: "must not be the publicly known development signing key outside development"
                .to_string(),
        });
    }
    Ok(())
}

/// SMTP credentials are optional, but only as a pair: a relay that requires
/// authentication needs both, and supplying only one is always a mistake
/// worth failing startup over rather than silently attempting an
/// unauthenticated connection.
fn validate_smtp_credentials_paired(
    has_username: bool,
    has_password: bool,
) -> Result<(), ConfigError> {
    match (has_username, has_password) {
        (true, false) => Err(ConfigError::InvalidValue {
            variable: "SMTP_PASSWORD",
            reason: "must be set because SMTP_USERNAME is set; supply both or neither".to_string(),
        }),
        (false, true) => Err(ConfigError::InvalidValue {
            variable: "SMTP_USERNAME",
            reason: "must be set because SMTP_PASSWORD is set; supply both or neither".to_string(),
        }),
        (false, false) | (true, true) => Ok(()),
    }
}

fn parse_bool(variable: &'static str, raw: &str) -> Result<bool, ConfigError> {
    match raw {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(ConfigError::InvalidValue {
            variable,
            reason: "must be exactly \"true\" or \"false\"".to_string(),
        }),
    }
}

/// Parses a positive integer and checks it falls within `range` (inclusive
/// on both ends), so an implausible value — zero, or a fat-fingered extra
/// digit — fails startup with a clear message instead of producing a
/// technically-valid but nonsensical token/session lifetime.
fn parse_u64_in_range(
    variable: &'static str,
    raw: &str,
    range: std::ops::RangeInclusive<u64>,
) -> Result<u64, ConfigError> {
    match raw.parse::<u64>() {
        Ok(value) if range.contains(&value) => Ok(value),
        _ => Err(ConfigError::InvalidValue {
            variable,
            reason: format!(
                "must be an integer between {} and {}",
                range.start(),
                range.end()
            ),
        }),
    }
}

/// Reads a variable that is legitimately optional in every environment —
/// not defaulted, but also never required. Distinct from
/// `required_or_dev_default`, which always resolves to either a value or an
/// error.
fn optional_string(variable: &'static str) -> Option<String> {
    match env::var(variable) {
        Ok(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn parse_port(variable: &'static str, raw: &str) -> Result<u16, ConfigError> {
    match raw.parse::<u16>() {
        Ok(0) | Err(_) => Err(ConfigError::InvalidValue {
            variable,
            reason: "must be a valid port number (1-65535)".to_string(),
        }),
        Ok(port) => Ok(port),
    }
}

fn parse_url(variable: &'static str, raw: &str) -> Result<Url, ConfigError> {
    Url::parse(raw).map_err(|err| ConfigError::InvalidValue {
        variable,
        reason: format!("must be a valid URL: {err}"),
    })
}

fn parse_ip(variable: &'static str, raw: &str) -> Result<IpAddr, ConfigError> {
    raw.parse::<IpAddr>()
        .map_err(|_| ConfigError::InvalidValue {
            variable,
            reason: "must be a valid IP address (e.g. 127.0.0.1 or 0.0.0.0)".to_string(),
        })
}

/// Validates that `raw` parses as a `tracing-subscriber` `EnvFilter`
/// directive string, so a malformed `RUST_LOG` (e.g. `tower_http=nonsense`,
/// an unparseable level after `=`) fails startup clearly instead of
/// silently falling back to a default filter (see [`crate::telemetry`]).
/// Note this doesn't catch every typo: a bare word with no `=level` (e.g.
/// `inf`) is valid `EnvFilter` syntax — it's just interpreted as a
/// target-only directive, not a level — so it parses successfully.
fn validate_log_filter(variable: &'static str, raw: &str) -> Result<String, ConfigError> {
    tracing_subscriber::EnvFilter::try_new(raw)
        .map(|_| raw.to_string())
        .map_err(|_| ConfigError::InvalidValue {
            variable,
            reason: "must be a valid tracing-subscriber filter directive".to_string(),
        })
}

/// A pragmatic (not full RFC 5322) email check: exactly one `@`, a non-empty
/// local part, and a non-empty domain part. Deliberately permissive about
/// the domain so single-label development hosts (e.g. `localhost`) pass.
fn validate_email(variable: &'static str, raw: &str) -> Result<String, ConfigError> {
    let invalid = || ConfigError::InvalidValue {
        variable,
        reason: "must be a valid email address".to_string(),
    };

    if raw.contains(char::is_whitespace) {
        return Err(invalid());
    }

    let mut parts = raw.split('@');
    let domain = match (parts.next(), parts.next(), parts.next()) {
        (Some(local), Some(domain), None) if !local.is_empty() && !domain.is_empty() => domain,
        _ => return Err(invalid()),
    };

    if domain.starts_with('.') || domain.ends_with('.') {
        return Err(invalid());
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

    /// Regression guard: an unsupported APP_ENV value must never be echoed
    /// back in the error, since a misconfigured deployment could swap
    /// APP_ENV with a sensitive variable's value.
    #[test]
    fn app_env_error_never_echoes_the_rejected_value() {
        let err = "postgres://user:secret@host/db"
            .parse::<AppEnv>()
            .unwrap_err();
        assert!(!err.to_string().contains("secret"));
        assert!(!err.to_string().contains("postgres://"));
    }

    #[test]
    fn parse_port_rejects_non_numeric_and_zero_values() {
        assert!(parse_port("HTTP_PORT", "not-a-port").is_err());
        assert!(parse_port("HTTP_PORT", "8080").is_ok());
        assert!(parse_port("HTTP_PORT", "70000").is_err());
        assert!(parse_port("HTTP_PORT", "0").is_err());
        assert!(parse_port("HTTP_PORT", "1").is_ok());
    }

    #[test]
    fn parse_url_rejects_malformed_urls() {
        assert!(parse_url("PUBLIC_APP_URL", "not a url").is_err());
        assert!(parse_url("PUBLIC_APP_URL", "https://example.com").is_ok());
    }

    #[test]
    fn parse_ip_accepts_v4_and_v6_and_rejects_hostnames() {
        assert!(parse_ip("HTTP_HOST", "127.0.0.1").is_ok());
        assert!(parse_ip("HTTP_HOST", "0.0.0.0").is_ok());
        assert!(parse_ip("HTTP_HOST", "::").is_ok());
        assert!(parse_ip("HTTP_HOST", "not-an-ip").is_err());
        assert!(parse_ip("HTTP_HOST", "").is_err());
    }

    #[test]
    fn validate_log_filter_accepts_valid_directives_and_rejects_malformed_ones() {
        assert!(validate_log_filter("RUST_LOG", "info").is_ok());
        assert!(validate_log_filter("RUST_LOG", "debug,tower_http=info,sqlx=warn").is_ok());
        // Malformed level after `=` fails; a bare mistyped level word does
        // not (it's valid EnvFilter syntax for a target-only directive) —
        // see the doc comment on `validate_log_filter`.
        assert!(validate_log_filter("RUST_LOG", "tower_http=nonsense").is_err());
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
            "us er@example.com",
            " user@example.com",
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

    #[test]
    fn smtp_tls_mode_parses_supported_values_and_rejects_others() {
        assert_eq!("none".parse::<SmtpTlsMode>().unwrap(), SmtpTlsMode::None);
        assert_eq!(
            "starttls".parse::<SmtpTlsMode>().unwrap(),
            SmtpTlsMode::StartTls
        );
        assert_eq!("tls".parse::<SmtpTlsMode>().unwrap(), SmtpTlsMode::Tls);
        assert!("STARTTLS".parse::<SmtpTlsMode>().is_err());
        assert!("ssl".parse::<SmtpTlsMode>().is_err());
        assert!("".parse::<SmtpTlsMode>().is_err());
    }

    #[test]
    fn validate_jwt_signing_key_strength_rejects_short_keys() {
        let short = SecretString::new("too-short".to_string());
        assert!(validate_jwt_signing_key_strength(&short, AppEnv::Development).is_err());

        let long_enough = SecretString::new("a".repeat(MIN_JWT_SIGNING_KEY_LEN));
        assert!(validate_jwt_signing_key_strength(&long_enough, AppEnv::Development).is_ok());
    }

    /// Regression guard: the development-only default key must itself pass
    /// the same strength check `Config::load` applies to every environment
    /// — otherwise a real deployment's minimum could silently be weaker
    /// than what development gets for free.
    #[test]
    fn dev_signing_key_default_satisfies_the_strength_check_in_development() {
        let key = SecretString::new(DEV_JWT_SIGNING_KEY.to_string());
        assert!(validate_jwt_signing_key_strength(&key, AppEnv::Development).is_ok());
    }

    /// The dev key is public (committed in this file and in
    /// `.env.development.example`), so it must never be accepted as a real
    /// staging/production signing key — even though it's long enough to
    /// pass the length check on its own.
    #[test]
    fn dev_signing_key_is_rejected_outside_development() {
        let key = SecretString::new(DEV_JWT_SIGNING_KEY.to_string());
        assert!(validate_jwt_signing_key_strength(&key, AppEnv::Staging).is_err());
        assert!(validate_jwt_signing_key_strength(&key, AppEnv::Production).is_err());
    }

    /// A different key of the same length as the dev key must not be
    /// caught by the dev-key check — only an exact match is rejected.
    #[test]
    fn a_sufficiently_long_non_dev_key_is_accepted_outside_development() {
        let key = SecretString::new("a".repeat(DEV_JWT_SIGNING_KEY.len()));
        assert!(validate_jwt_signing_key_strength(&key, AppEnv::Staging).is_ok());
        assert!(validate_jwt_signing_key_strength(&key, AppEnv::Production).is_ok());
    }

    #[test]
    fn parse_bool_accepts_only_exact_true_or_false() {
        assert!(parse_bool("X", "true").unwrap());
        assert!(!parse_bool("X", "false").unwrap());
        assert!(parse_bool("X", "True").is_err());
        assert!(parse_bool("X", "1").is_err());
        assert!(parse_bool("X", "").is_err());
    }

    #[test]
    fn parse_u64_in_range_rejects_zero_non_numeric_and_out_of_range_values() {
        assert!(parse_u64_in_range("X", "0", 1..=100).is_err());
        assert!(parse_u64_in_range("X", "-1", 1..=100).is_err());
        assert!(parse_u64_in_range("X", "not-a-number", 1..=100).is_err());
        assert!(parse_u64_in_range("X", "101", 1..=100).is_err());
        assert!(parse_u64_in_range("X", "50", 1..=100).is_ok());
    }

    #[test]
    fn smtp_username_and_password_must_be_supplied_together() {
        assert!(validate_smtp_credentials_paired(false, false).is_ok());
        assert!(validate_smtp_credentials_paired(true, true).is_ok());
        assert!(validate_smtp_credentials_paired(true, false).is_err());
        assert!(validate_smtp_credentials_paired(false, true).is_err());
    }

    /// Regression guard: `Config`'s hand-written `Debug` must never leak a
    /// secret through the fields introduced for authentication/SMTP, same
    /// as it already protects `database_url`.
    #[test]
    fn config_debug_never_exposes_secrets() {
        let mut config = Config::test_default();
        config.auth_jwt_signing_key =
            SecretString::new("super-secret-jwt-signing-key-value".into());
        config.smtp_password = Some(SecretString::new("super-secret-smtp-password".into()));

        let rendered = format!("{config:?}");
        assert!(!rendered.contains("super-secret-jwt-signing-key-value"));
        assert!(!rendered.contains("super-secret-smtp-password"));
    }
}
