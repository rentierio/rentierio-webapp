CREATE TABLE deposit_transactions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    contract_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('receipt', 'increase', 'partial_return', 'final_return', 'deduction', 'reversal', 'correction')),
    amount_minor BIGINT NOT NULL CHECK (amount_minor > 0 AND amount_minor <= 10000000000),
    balance_effect_minor BIGINT NOT NULL CHECK (balance_effect_minor != 0 AND abs(balance_effect_minor) <= 10000000000),
    currency_code TEXT NOT NULL CHECK (currency_code IN ('CZK', 'EUR', 'USD')),
    occurred_on DATE NOT NULL,
    reason TEXT CHECK (reason IS NULL OR (reason = btrim(reason) AND char_length(reason) BETWEEN 1 AND 1000)),
    reverses_transaction_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT deposit_transactions_contract_workspace_fkey FOREIGN KEY (contract_id, workspace_id)
        REFERENCES rental_contracts (id, workspace_id) ON DELETE CASCADE,
    CONSTRAINT deposit_transactions_reversal_shape CHECK (
        (kind = 'reversal' AND reverses_transaction_id IS NOT NULL)
        OR (kind != 'reversal' AND reverses_transaction_id IS NULL)
    ),
    CONSTRAINT deposit_transactions_reason_required CHECK (kind NOT IN ('deduction', 'correction', 'reversal') OR reason IS NOT NULL),
    CONSTRAINT deposit_transactions_effect_matches_kind CHECK (
        (kind IN ('receipt', 'increase') AND balance_effect_minor = amount_minor)
        OR (kind IN ('partial_return', 'final_return', 'deduction') AND balance_effect_minor = -amount_minor)
        OR (kind IN ('correction', 'reversal') AND abs(balance_effect_minor) = amount_minor)
    ),
    CONSTRAINT deposit_transactions_identity_workspace_unique UNIQUE (id, contract_id, workspace_id),
    CONSTRAINT deposit_transactions_reversal_target_fkey
        FOREIGN KEY (reverses_transaction_id, contract_id, workspace_id)
        REFERENCES deposit_transactions (id, contract_id, workspace_id),
    CONSTRAINT deposit_transactions_reversal_target_unique UNIQUE (reverses_transaction_id)
);

CREATE INDEX deposit_transactions_contract_timeline_idx
    ON deposit_transactions (workspace_id, contract_id, occurred_on, created_at, id);

CREATE FUNCTION enforce_deposit_transaction_reversal() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE target deposit_transactions%ROWTYPE;
BEGIN
    IF NEW.kind = 'reversal' THEN
        SELECT * INTO target FROM deposit_transactions
        WHERE id = NEW.reverses_transaction_id
          AND contract_id = NEW.contract_id
          AND workspace_id = NEW.workspace_id
          AND kind != 'reversal'
        FOR UPDATE;
        IF NOT FOUND OR NEW.amount_minor != target.amount_minor
            OR NEW.currency_code != target.currency_code
            OR NEW.balance_effect_minor != -target.balance_effect_minor THEN
            RAISE EXCEPTION 'invalid deposit reversal' USING ERRCODE = '23514',
                CONSTRAINT = 'deposit_transactions_reversal_matches_target';
        END IF;
    END IF;
    RETURN NEW;
END $$;

CREATE TRIGGER deposit_transactions_reversal_guard
BEFORE INSERT ON deposit_transactions
FOR EACH ROW EXECUTE FUNCTION enforce_deposit_transaction_reversal();

CREATE FUNCTION prevent_deposit_transaction_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'deposit transactions are immutable' USING ERRCODE = '23514',
        CONSTRAINT = 'deposit_transactions_immutable';
END $$;

CREATE TRIGGER deposit_transactions_immutable
BEFORE UPDATE OR DELETE ON deposit_transactions
FOR EACH ROW EXECUTE FUNCTION prevent_deposit_transaction_mutation();

CREATE FUNCTION prevent_contract_currency_change_with_deposits() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.currency_code != OLD.currency_code AND EXISTS (
        SELECT 1 FROM deposit_transactions
        WHERE contract_id = OLD.id AND workspace_id = OLD.workspace_id
    ) THEN
        RAISE EXCEPTION 'contract currency cannot change after deposit activity' USING ERRCODE = '23514',
            CONSTRAINT = 'rental_contracts_deposit_currency_immutable';
    END IF;
    RETURN NEW;
END $$;

CREATE TRIGGER rental_contracts_deposit_currency_guard
BEFORE UPDATE OF currency_code ON rental_contracts
FOR EACH ROW EXECUTE FUNCTION prevent_contract_currency_change_with_deposits();
