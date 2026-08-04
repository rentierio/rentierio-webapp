//! Refresh-token cookie construction.
//!
//! Setting and clearing the cookie use the exact same name/path/domain
//! attributes — browsers match a clearing `Set-Cookie` to the cookie it
//! should remove by those attributes, so any mismatch (e.g. a different
//! `Path`) would silently leave the original cookie in place.

use axum_extra::extract::cookie::{Cookie, SameSite};

use crate::config::Config;

/// Browser-visible path for the refresh cookie: the frontend only ever
/// calls same-origin `/api/auth/*` routes (see the root README's "API
/// access and the `/api` proxy" section), even though this Rust API
/// itself mounts the same routes at `/auth/*` — the `/api` prefix is
/// stripped by the Vite dev-server proxy in development and is expected
/// to be stripped by a reverse proxy in staging/production. The cookie's
/// `Path` attribute is matched against the browser's request URL, not
/// this server's own routing, so it must reflect the browser-visible
/// path.
const COOKIE_PATH: &str = "/api/auth";

fn apply_shared_attributes(config: &Config, mut cookie: Cookie<'static>) -> Cookie<'static> {
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Lax);
    cookie.set_secure(config.auth_cookie_secure);
    cookie.set_path(COOKIE_PATH);
    if let Some(domain) = &config.auth_cookie_domain {
        cookie.set_domain(domain.clone());
    }
    cookie
}

/// Builds the `Set-Cookie` value for a freshly issued or rotated refresh
/// token. `value` is the complete opaque token (see
/// `crate::auth::tokens::generate_refresh_token`).
pub fn set_refresh_cookie(config: &Config, value: String) -> Cookie<'static> {
    let mut cookie = Cookie::new(config.auth_refresh_cookie_name.clone(), value);
    cookie.set_max_age(time::Duration::days(
        config.auth_refresh_session_ttl_days as i64,
    ));
    apply_shared_attributes(config, cookie)
}

/// Builds the `Set-Cookie` value that clears the refresh cookie (logout,
/// or any refresh/verify failure that must leave the client signed out).
pub fn clear_refresh_cookie(config: &Config) -> Cookie<'static> {
    let mut cookie = Cookie::new(config.auth_refresh_cookie_name.clone(), "");
    cookie.make_removal();
    apply_shared_attributes(config, cookie)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppEnv, SmtpTlsMode};
    use crate::secret::SecretString;

    fn test_config() -> Config {
        Config {
            app_env: AppEnv::Development,
            public_app_url: url::Url::parse("http://localhost:3000").unwrap(),
            http_host: "127.0.0.1".parse().unwrap(),
            http_port: 8080,
            database_url: "postgres://user:pass@127.0.0.1:1/db".to_string(),
            rust_log: "info".to_string(),
            smtp_host: "127.0.0.1".to_string(),
            smtp_port: 1025,
            smtp_from: "tenant-app@localhost".to_string(),
            smtp_username: None,
            smtp_password: None,
            smtp_tls_mode: SmtpTlsMode::None,
            auth_jwt_signing_key: SecretString::new("a".repeat(32)),
            auth_jwt_issuer: "rentierio-test".to_string(),
            auth_jwt_audience: "rentierio-test".to_string(),
            auth_access_token_ttl_seconds: 900,
            auth_magic_link_ttl_seconds: 900,
            auth_magic_link_cooldown_seconds: 60,
            auth_refresh_session_ttl_days: 60,
            auth_refresh_cookie_name: "rentierio_refresh".to_string(),
            auth_cookie_secure: true,
            auth_cookie_domain: None,
        }
    }

    #[test]
    fn set_cookie_has_the_expected_security_attributes() {
        let config = test_config();
        let cookie = set_refresh_cookie(&config, "session-id.secret-value".to_string());

        assert_eq!(cookie.name(), "rentierio_refresh");
        assert_eq!(cookie.value(), "session-id.secret-value");
        assert!(cookie.http_only().unwrap());
        assert_eq!(cookie.same_site(), Some(SameSite::Lax));
        assert!(cookie.secure().unwrap());
        assert_eq!(cookie.path(), Some("/api/auth"));
        assert_eq!(
            cookie.max_age(),
            Some(time::Duration::days(
                config.auth_refresh_session_ttl_days as i64
            ))
        );
    }

    #[test]
    fn clear_cookie_shares_the_set_cookies_matching_attributes() {
        let config = test_config();
        let set = set_refresh_cookie(&config, "value".to_string());
        let cleared = clear_refresh_cookie(&config);

        assert_eq!(set.name(), cleared.name());
        assert_eq!(set.path(), cleared.path());
        assert_eq!(set.domain(), cleared.domain());
        assert_eq!(set.http_only(), cleared.http_only());
        assert_eq!(set.same_site(), cleared.same_site());
        assert_eq!(set.secure(), cleared.secure());
    }

    #[test]
    fn clear_cookie_has_an_empty_value_and_is_expired() {
        let config = test_config();
        let cookie = clear_refresh_cookie(&config);

        assert_eq!(cookie.value(), "");
        let max_age = cookie.max_age().expect("removal cookie must set Max-Age");
        assert!(max_age <= time::Duration::ZERO);
    }

    #[test]
    fn cookie_secure_flag_follows_config() {
        let mut config = test_config();
        config.auth_cookie_secure = false;
        let cookie = set_refresh_cookie(&config, "value".to_string());
        assert!(!cookie.secure().unwrap());
    }

    #[test]
    fn cookie_domain_is_set_when_configured() {
        let mut config = test_config();
        config.auth_cookie_domain = Some("example.com".to_string());
        let cookie = set_refresh_cookie(&config, "value".to_string());
        assert_eq!(cookie.domain(), Some("example.com"));
    }
}
