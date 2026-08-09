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

/// Minimal HTML escaping for the two dynamic values interpolated into
/// [`MAGIC_LINK_HTML_TEMPLATE`] (the verify URL, shown both as an `href` and
/// as visible text, and the TTL description). Neither is expected to
/// contain HTML-significant characters in practice, but both are escaped
/// defensively before interpolation rather than trusted as pre-sanitized.
fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A self-contained HTML email (table-based layout, inline styles) so it
/// renders consistently across mail clients that ignore `<style>` blocks:
/// the Rentierio logo mark, a two-step instruction list, a large call-to-
/// action button, and — in case the button doesn't render as a clickable
/// link in some client — the same URL spelled out as plain text at the
/// bottom. `__VERIFY_URL__` and `__TTL__` are placeholders substituted by
/// [`build_magic_link_message`]; using string replacement rather than
/// `format!` avoids having to escape every literal `{`/`}` in the CSS below.
const MAGIC_LINK_HTML_TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="cs">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<meta name="color-scheme" content="light">
<meta name="supported-color-schemes" content="light">
<title>Přihlašovací odkaz do aplikace Rentierio</title>
<style>
  body, table, td { -webkit-text-size-adjust: 100%; -ms-text-size-adjust: 100%; }
  table { border-collapse: collapse !important; }
  @media (max-width: 600px) {
    .email-container { width: 100% !important; }
    .email-padding { padding-left: 24px !important; padding-right: 24px !important; }
  }
</style>
</head>
<body style="margin:0; padding:0; background-color:#f1f5f9;">
  <div style="display:none; max-height:0; overflow:hidden; mso-hide:all; font-size:1px; color:#f1f5f9; line-height:1px;">
    Klikněte na tlačítko a přihlaste se do aplikace Rentierio.
  </div>
  <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="background-color:#f1f5f9;">
    <tr>
      <td align="center" style="padding: 40px 16px;">
        <table role="presentation" width="480" cellpadding="0" cellspacing="0" border="0" class="email-container" style="width:480px; max-width:480px;">
          <tr>
            <td align="center" style="padding-bottom: 24px;">
              <table role="presentation" cellpadding="0" cellspacing="0" border="0">
                <tr>
                  <td align="center" valign="middle" bgcolor="#1d4ed8" width="40" height="40" style="width:40px; height:40px; border-radius:10px; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif; font-size:20px; font-weight:700; color:#ffffff;">R</td>
                  <td style="width:10px; font-size:0;">&nbsp;</td>
                  <td align="left" valign="middle" style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif; font-size:18px; font-weight:700; color:#0f172a;">Rentierio</td>
                </tr>
              </table>
            </td>
          </tr>
          <tr>
            <td class="email-padding" bgcolor="#ffffff" style="padding: 40px; border-radius: 16px; border: 1px solid #e2e8f0; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif;">
              <h1 style="margin:0 0 16px; font-size:20px; line-height:28px; font-weight:700; color:#0f172a;">Přihlášení do aplikace Rentierio</h1>
              <p style="margin:0 0 20px; font-size:15px; line-height:24px; color:#475569;">Obdrželi jsme žádost o přihlášení k vašemu účtu. Stačí dokončit dva kroky:</p>
              <table role="presentation" cellpadding="0" cellspacing="0" border="0" style="margin: 0 0 28px;">
                <tr>
                  <td valign="top" width="28" style="padding-bottom:12px;">
                    <table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr><td align="center" valign="middle" bgcolor="#eff6ff" width="22" height="22" style="width:22px; height:22px; border-radius:11px; font-size:12px; font-weight:700; color:#1d4ed8; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif;">1</td></tr></table>
                  </td>
                  <td valign="top" style="padding-bottom:12px; padding-left:10px; font-size:14px; line-height:22px; color:#334155; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif;">Klikněte na tlačítko „Přihlásit se“ níže.</td>
                </tr>
                <tr>
                  <td valign="top" width="28">
                    <table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr><td align="center" valign="middle" bgcolor="#eff6ff" width="22" height="22" style="width:22px; height:22px; border-radius:11px; font-size:12px; font-weight:700; color:#1d4ed8; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif;">2</td></tr></table>
                  </td>
                  <td valign="top" style="padding-left:10px; font-size:14px; line-height:22px; color:#334155; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif;">Budete rovnou přihlášeni — žádné heslo není potřeba.</td>
                </tr>
              </table>
              <table role="presentation" cellpadding="0" cellspacing="0" border="0" style="margin: 0 0 20px;">
                <tr>
                  <td align="center" bgcolor="#1d4ed8" style="border-radius:8px;">
                    <a href="__VERIFY_URL__" target="_blank" style="display:inline-block; padding:16px 48px; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif; font-size:16px; font-weight:600; color:#ffffff; text-decoration:none; border-radius:8px;">Přihlásit se</a>
                  </td>
                </tr>
              </table>
              <p style="margin:0 0 28px; font-size:13px; line-height:20px; color:#94a3b8;">Odkaz je platný __TTL__ a lze jej použít pouze jednou.</p>
              <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="border-top:1px solid #e2e8f0; margin-bottom:20px;"><tr><td>&nbsp;</td></tr></table>
              <p style="margin:0 0 8px; font-size:13px; line-height:20px; color:#64748b;">Pokud tlačítko nefunguje, zkopírujte a otevřete tento odkaz ve svém prohlížeči:</p>
              <p style="margin:0; font-size:13px; line-height:20px; word-break:break-all;"><a href="__VERIFY_URL__" style="color:#1d4ed8;">__VERIFY_URL__</a></p>
            </td>
          </tr>
          <tr>
            <td align="center" style="padding: 24px 16px 0; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif;">
              <p style="margin:0; font-size:12px; line-height:18px; color:#94a3b8;">Pokud jste o přihlášení nežádali, tento e-mail prosím ignorujte.</p>
            </td>
          </tr>
        </table>
      </td>
    </tr>
  </table>
</body>
</html>"##;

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
         1. Otevřete tento odkaz:\n\
         {verify_url}\n\
         2. Budete rovnou přihlášeni – žádné heslo není potřeba.\n\
         \n\
         Odkaz je platný {ttl_description} a lze jej použít pouze jednou.\n\
         Pokud jste o přihlášení nežádali, tento e-mail prosím ignorujte.\n"
    );

    let html_body = MAGIC_LINK_HTML_TEMPLATE
        .replace("__VERIFY_URL__", &escape_html(verify_url))
        .replace("__TTL__", &escape_html(ttl_description));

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

    /// Sends a real email through the local Mailpit instance started by
    /// `task dev:up` — proves the SMTP transport actually connects and
    /// delivers, not just that the message builds. Does not verify
    /// delivery through Mailpit's HTTP API (that's `frontend/e2e/auth.spec.ts`'s
    /// job) — only that `send_magic_link_email` completes without error
    /// against a real unauthenticated relay.
    #[tokio::test]
    #[ignore = "requires Mailpit (task dev:up); run via task test:integration"]
    async fn sends_a_real_email_through_mailpit() {
        let config = Config::test_default();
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
