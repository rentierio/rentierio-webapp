-- Supports a short grace period for the refresh-token rotation race that
-- happens when a browser has multiple tabs open on the same session: two
-- tabs can present the same (still-valid-when-sent) refresh secret at
-- nearly the same time, and without tracking the immediately-superseded
-- secret there is no way to distinguish that from an attacker replaying a
-- stolen, already-rotated token — both look identical ("presented secret
-- doesn't match the current hash") from the row alone.
--
-- last_used_at doubles as "when was the current hash set": it is updated
-- exactly when refresh_token_hash rotates, so no separate rotated_at
-- column is needed.
ALTER TABLE sessions
    ADD COLUMN previous_refresh_token_hash BYTEA
        CHECK (previous_refresh_token_hash IS NULL OR octet_length(previous_refresh_token_hash) = 32);
