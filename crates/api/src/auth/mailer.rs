//! Magic-link email delivery via SMTP (Mailpit in development, a real
//! relay in staging/production).
//!
//! This module never logs a token, a complete login URL, or an email
//! body — on failure it logs only the transport-level error, which
//! describes a connection/authentication problem, not message content.

use lettre::message::header::ContentType;
use lettre::message::{MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::config::{Config, SmtpTlsMode};

#[derive(Debug, thiserror::Error)]
#[error("failed to send email")]
pub struct MailerError;

fn build_transport(config: &Config) -> Result<AsyncSmtpTransport<Tokio1Executor>, MailerError> {
    let mut builder = match config.smtp_tls_mode {
        SmtpTlsMode::None => {
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.smtp_host)
                .port(config.smtp_port)
        }
        SmtpTlsMode::StartTls => {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.smtp_host)
                .map_err(|err| {
                    tracing::warn!(error = %err, "failed to configure SMTP STARTTLS transport");
                    MailerError
                })?
                .port(config.smtp_port)
        }
        SmtpTlsMode::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(&config.smtp_host)
            .map_err(|err| {
                tracing::warn!(error = %err, "failed to configure SMTP TLS transport");
                MailerError
            })?
            .port(config.smtp_port),
    };

    if let (Some(username), Some(password)) = (&config.smtp_username, &config.smtp_password) {
        builder = builder.credentials(Credentials::new(
            username.clone(),
            password.expose_secret().to_string(),
        ));
    }

    Ok(builder.build())
}

/// Builds (without sending) the magic-link email. Split out from
/// [`send_magic_link_email`] so its content can be unit-tested without a
/// running SMTP server.
fn build_magic_link_message(
    from: &str,
    to: &str,
    verify_url: &str,
    ttl_description: &str,
) -> Result<Message, MailerError> {
    let text_body = format!(
        "Přihlašovací odkaz do aplikace Rentierio\n\
         \n\
         Pro přihlášení otevřete tento odkaz:\n\
         {verify_url}\n\
         \n\
         Odkaz je platný {ttl_description} a lze jej použít pouze jednou.\n\
         Pokud jste o přihlášení nežádali, tento e-mail prosím ignorujte.\n"
    );

    let html_body = format!(
        "<p>Přihlašovací odkaz do aplikace Rentierio</p>\
         <p><a href=\"{verify_url}\">Přihlásit se</a></p>\
         <p>Odkaz je platný {ttl_description} a lze jej použít pouze jednou.</p>\
         <p>Pokud jste o přihlášení nežádali, tento e-mail prosím ignorujte.</p>"
    );

    Message::builder()
        .from(from.parse().map_err(|_| MailerError)?)
        .to(to.parse().map_err(|_| MailerError)?)
        .subject("Přihlašovací odkaz do aplikace Rentierio")
        .multipart(
            // No explicit Content-Transfer-Encoding: lettre picks
            // quoted-printable automatically once a line (the link, which
            // can easily exceed the 76-character soft limit) is too long
            // for 7bit/8bit — standard, universally supported by real mail
            // relays and by Mailpit.
            MultiPart::alternative()
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_PLAIN)
                        .body(text_body),
                )
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_HTML)
                        .body(html_body),
                ),
        )
        .map_err(|_| MailerError)
}

/// Sends a magic-link email. `verify_url` must already be the complete
/// link (including its `#token=...` fragment) — this function only builds
/// and sends the message, it never generates or hashes tokens itself (see
/// `crate::auth::tokens`).
pub async fn send_magic_link_email(
    config: &Config,
    to: &str,
    verify_url: &str,
) -> Result<(), MailerError> {
    let ttl_description = format_ttl(config.auth_magic_link_ttl_seconds);
    let message = build_magic_link_message(&config.smtp_from, to, verify_url, &ttl_description)?;
    let transport = build_transport(config)?;

    // Deliberately not `error = %err`: a relay's rejection response can
    // echo the recipient address back in its text (e.g. "550 5.1.1
    // <user@...>: Recipient address rejected"), which would leak it into
    // logs — exactly what this module's doc comment promises not to do.
    transport.send(message).await.map_err(|_| {
        tracing::warn!("failed to send magic-link email via SMTP");
        MailerError
    })?;

    Ok(())
}

/// Picks the correct Czech accusative form for a count of a feminine unit
/// noun (e.g. "minuta"/"sekunda"). Unlike Russian/Polish, standard Czech
/// does not apply the singular/few forms to compound numbers by their
/// last digit — only the literal counts 1 and 2-4 take them ("21 minut",
/// not "21 minutu"; "22 minut", not "22 minuty"); every other count (0,
/// 5+, 11-20, and all compounds) takes the many/genitive-plural form.
/// This matches Unicode CLDR's plural rule for `cs`.
fn czech_unit_form(count: u64, singular: &str, few: &str, many: &str) -> String {
    let form = match count {
        1 => singular,
        2..=4 => few,
        _ => many,
    };
    format!("{count} {form}")
}

/// Renders a TTL as a short, grammatically correct Czech duration
/// description, in whichever unit keeps it non-zero — a sub-minute TTL
/// (unusual, but not forbidden by configuration) must never read as "0
/// minut".
fn format_ttl(ttl_seconds: u64) -> String {
    if ttl_seconds < 60 {
        czech_unit_form(ttl_seconds, "sekundu", "sekundy", "sekund")
    } else {
        czech_unit_form(ttl_seconds / 60, "minutu", "minuty", "minut")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal quoted-printable decoder for test assertions only: strips
    /// soft line breaks (`=` at end of line) and decodes `=XX` hex escapes.
    /// The real message is quoted-printable encoded (see the comment on
    /// `build_magic_link_message`'s `.multipart(...)` call) because the
    /// link can easily exceed the 76-character soft line-length limit that
    /// would otherwise be required for 7bit/8bit — so asserting on the raw
    /// formatted message would otherwise see `=3D` instead of `=`, etc.
    fn decode_quoted_printable(input: &str) -> String {
        let unwrapped = input.replace("=\r\n", "").replace("=\n", "");
        let bytes = unwrapped.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'=' && i + 2 < bytes.len() {
                if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(byte) = u8::from_str_radix(hex, 16) {
                        out.push(byte);
                        i += 3;
                        continue;
                    }
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn builds_a_message_with_both_text_and_html_parts_containing_the_link() {
        let message = build_magic_link_message(
            "tenant-app@localhost",
            "owner@example.test",
            "http://127.0.0.1:3000/auth/verify#token=abc123",
            "15 minut",
        )
        .unwrap();

        let formatted = String::from_utf8(message.formatted()).unwrap();
        let decoded = decode_quoted_printable(&formatted);
        assert!(decoded.contains("http://127.0.0.1:3000/auth/verify#token=abc123"));
        assert!(formatted.contains("text/plain"));
        assert!(formatted.contains("text/html"));
        assert!(decoded.contains("15 minut"));
    }

    #[test]
    fn rejects_an_invalid_recipient_address() {
        let result = build_magic_link_message(
            "tenant-app@localhost",
            "not-an-email",
            "http://127.0.0.1:3000/auth/verify#token=abc123",
            "15 minut",
        );
        assert!(result.is_err());
    }

    #[test]
    fn format_ttl_never_renders_as_zero_minutes() {
        assert_eq!(format_ttl(900), "15 minut");
        assert_eq!(format_ttl(30), "30 sekund");
    }

    #[test]
    fn format_ttl_uses_correct_czech_grammatical_number() {
        // Singular (literal 1 -> accusative "minutu"/"sekundu").
        assert_eq!(format_ttl(60), "1 minutu");
        assert_eq!(format_ttl(1), "1 sekundu");
        // "Few" (literal 2-4 -> accusative plural "minuty"/"sekundy").
        assert_eq!(format_ttl(120), "2 minuty");
        assert_eq!(format_ttl(240), "4 minuty");
        assert_eq!(format_ttl(3), "3 sekundy");
        // "Many" (0, 5+, and — unlike Russian/Polish — every compound
        // number regardless of its last digit -> genitive plural
        // "minut"/"sekund").
        assert_eq!(format_ttl(300), "5 minut");
        assert_eq!(format_ttl(0), "0 sekund");
        assert_eq!(format_ttl(11 * 60), "11 minut");
        assert_eq!(format_ttl(21 * 60), "21 minut");
        assert_eq!(format_ttl(22 * 60), "22 minut");
        assert_eq!(format_ttl(25 * 60), "25 minut");
    }

    fn mailpit_config() -> Config {
        use crate::config::AppEnv;
        use crate::secret::SecretString;

        Config {
            app_env: AppEnv::Development,
            public_app_url: url::Url::parse("http://127.0.0.1:3000").unwrap(),
            http_host: "127.0.0.1".parse().unwrap(),
            http_port: 8080,
            database_url: "postgres://user:pass@127.0.0.1:1/db".to_string(),
            rust_log: "info".to_string(),
            // Matches compose.dev.yml's Mailpit SMTP port.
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
            auth_cookie_secure: false,
            auth_cookie_domain: None,
        }
    }

    /// Sends a real email through the local Mailpit instance started by
    /// `task dev:up` — proves the SMTP transport actually connects and
    /// delivers, not just that the message builds. Does not verify
    /// delivery through Mailpit's HTTP API (that's `frontend/e2e/auth.spec.ts`'s
    /// job) — only that `send_magic_link_email` completes without error
    /// against a real unauthenticated relay.
    #[tokio::test]
    #[ignore = "requires Mailpit (task dev:up); run via task test:integration"]
    async fn sends_a_real_email_through_mailpit() {
        let config = mailpit_config();
        let to = format!("mailer-test-{}@example.test", uuid::Uuid::new_v4());

        send_magic_link_email(
            &config,
            &to,
            "http://127.0.0.1:3000/auth/verify#token=test-token",
        )
        .await
        .unwrap();
    }
}
