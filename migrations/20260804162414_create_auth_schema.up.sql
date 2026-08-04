-- Authentication and workspace-boundary schema: users, workspaces,
-- workspace_memberships, magic_link_tokens, sessions.
--
-- A workspace is one landlord's isolated application area. Every future
-- business table must carry a workspace_id and every query against it must
-- constrain the active workspace (see CLAUDE.md). This migration
-- introduces that boundary without any business
-- (property/tenant/contract/...) tables.

-- gen_random_uuid() is built into PostgreSQL core since version 13 — no
-- pgcrypto/uuid-ossp extension needed on the postgres:16-alpine image this
-- project uses.

CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email TEXT NOT NULL,
    normalized_email TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT users_normalized_email_unique UNIQUE (normalized_email)
);

CREATE TABLE workspaces (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE workspace_memberships (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('owner', 'member')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT workspace_memberships_workspace_user_unique UNIQUE (workspace_id, user_id)
);

CREATE INDEX workspace_memberships_user_id_idx ON workspace_memberships (user_id);

-- Magic-link tokens: short-lived, single-use, never stored in plaintext —
-- only their SHA-256 hash (32 bytes) is persisted.
CREATE TABLE magic_link_tokens (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash BYTEA NOT NULL CHECK (octet_length(token_hash) = 32),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ,
    CONSTRAINT magic_link_tokens_token_hash_unique UNIQUE (token_hash)
);

-- Supports the per-user cooldown check ("has this user requested a link in
-- the last N seconds") and expiring old tokens.
CREATE INDEX magic_link_tokens_user_id_created_at_idx
    ON magic_link_tokens (user_id, created_at DESC);
CREATE INDEX magic_link_tokens_expires_at_idx ON magic_link_tokens (expires_at);

-- Refresh sessions: long-lived, revocable, identified by an opaque
-- "<session id>.<random secret>" token. Only the secret's SHA-256 hash
-- (32 bytes) is persisted; the session id itself is not secret (it only
-- locates the row).
CREATE TABLE sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    refresh_token_hash BYTEA NOT NULL CHECK (octet_length(refresh_token_hash) = 32),
    -- Bounded, non-sensitive metadata only — no IP addresses, kept out
    -- deliberately (see CLAUDE.md).
    user_agent VARCHAR(256),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    last_used_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoked_at TIMESTAMPTZ,
    CONSTRAINT sessions_refresh_token_hash_unique UNIQUE (refresh_token_hash)
);

CREATE INDEX sessions_user_id_idx ON sessions (user_id);
CREATE INDEX sessions_workspace_id_idx ON sessions (workspace_id);
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at);
