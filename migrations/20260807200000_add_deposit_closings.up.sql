-- A guided closing is an immutable grouping of deductions and final return
-- movements. It deliberately has its own stable ID so handover protocols and
-- settlements can reference it once the document domain is introduced.
CREATE TABLE deposit_closings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    contract_id UUID NOT NULL,
    occurred_on DATE NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT deposit_closings_contract_workspace_fkey
        FOREIGN KEY (contract_id, workspace_id)
        REFERENCES rental_contracts (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT deposit_closings_id_workspace_contract_unique
        UNIQUE (id, workspace_id, contract_id)
);

ALTER TABLE deposit_transactions
    ADD COLUMN closing_id UUID,
    ADD CONSTRAINT deposit_transactions_closing_contract_workspace_fkey
        FOREIGN KEY (closing_id, workspace_id, contract_id)
        REFERENCES deposit_closings (id, workspace_id, contract_id);

CREATE INDEX deposit_closings_workspace_contract_occurred_idx
    ON deposit_closings (workspace_id, contract_id, occurred_on, created_at);
CREATE INDEX deposit_transactions_closing_idx
    ON deposit_transactions (closing_id)
    WHERE closing_id IS NOT NULL;
