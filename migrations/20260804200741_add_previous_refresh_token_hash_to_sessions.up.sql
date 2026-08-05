-- Supports a short grace period for the refresh-token rotation race that
-- happens when a browser has multiple tabs open on the same session: two
-- tabs can present the same (still-valid-when-sent) refresh secret at
-- nearly the same time, and without tracking the immediately-superseded
-- secret there is no way to distinguish that from an attacker replaying a
-- stolen, already-rotated token — both look identical ("presented secret
-- doesn't match the current hash") from the row alone.
--
-- last_used_at doubles as "when was the current hash's grace window
-- opened": it is updated on a primary rotation (a request presenting the
-- current secret) but deliberately left untouched on a secondary,
-- grace-period rotation (a racing tab presenting the just-superseded
-- secret), so no separate rotated_at column is needed. This means
-- last_used_at no longer reflects literal last-request time once a grace
-- rotation has happened — there is no other reader of this column today,
-- but a future feature (e.g. a "last active" display or idle-timeout
-- expiry) must account for that before relying on it.
ALTER TABLE sessions
    ADD COLUMN previous_refresh_token_hash BYTEA
        CHECK (previous_refresh_token_hash IS NULL OR octet_length(previous_refresh_token_hash) = 32);
