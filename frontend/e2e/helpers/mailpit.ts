// Talks to Mailpit's HTTP API (see compose.dev.yml) to retrieve the actual
// magic-link email a test triggered, instead of reading the token out of
// the database or stubbing the mailer — this is what makes the auth e2e
// suite a genuine end-to-end test of the real SMTP delivery path.
const MAILPIT_URL = process.env.MAILPIT_URL ?? "http://127.0.0.1:8025";

// Relies on the mailer template (crates/api/src/auth/mailer.rs) putting the
// link alone on its own line — `\S+` would over-match trailing punctuation
// if the URL were ever inlined into surrounding prose instead.
const MAGIC_LINK_PATTERN = /(https?:\/\/\S+\/auth\/verify#token=\S+)/;

interface MailpitSearchResult {
  messages: { ID: string }[];
}

interface MailpitMessage {
  Text: string;
}

/**
 * Polls Mailpit's search API for the most recent message sent to
 * `recipient` and extracts the magic-link URL from its plain-text body.
 * Each test uses a unique, never-reused recipient address, so this never
 * needs to distinguish "our" message from another test's or a stale one
 * left over from manual testing.
 */
export async function waitForMagicLinkUrl(
  recipient: string,
  timeoutMs = 10_000,
): Promise<string> {
  const deadline = Date.now() + timeoutMs;

  while (Date.now() < deadline) {
    const searchResponse = await fetch(
      `${MAILPIT_URL}/api/v1/search?query=${encodeURIComponent(`to:${recipient}`)}`,
    );
    const search = (await searchResponse.json()) as MailpitSearchResult;
    const latest = search.messages[0];

    if (latest) {
      const messageResponse = await fetch(`${MAILPIT_URL}/api/v1/message/${latest.ID}`);
      const message = (await messageResponse.json()) as MailpitMessage;
      const match = MAGIC_LINK_PATTERN.exec(message.Text);
      if (match) {
        return match[1];
      }
    }

    await new Promise((resolve) => setTimeout(resolve, 250));
  }

  throw new Error(`Timed out waiting for a magic-link email to ${recipient}`);
}

/**
 * Confirms no message arrives for `recipient` within `windowMs` — used to
 * assert the no-account-enumeration behavior (an unknown email address
 * gets the same generic response, but no actual email is sent).
 */
export async function expectNoMagicLinkEmail(recipient: string, windowMs = 2_000): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, windowMs));

  const searchResponse = await fetch(
    `${MAILPIT_URL}/api/v1/search?query=${encodeURIComponent(`to:${recipient}`)}`,
  );
  const search = (await searchResponse.json()) as MailpitSearchResult;
  if (search.messages.length > 0) {
    throw new Error(`Expected no magic-link email to ${recipient}, but one was sent`);
  }
}
