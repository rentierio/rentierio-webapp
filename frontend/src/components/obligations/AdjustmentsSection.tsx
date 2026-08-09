import { useState } from "react";

import type { Adjustment, CreateAdjustmentInput } from "@/api/adjustments";
import { ApiRequestError } from "@/api/http";
import { useAdjustments, useCreateAdjustment } from "@/api/useAdjustments";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { CreateAdjustmentDialog } from "@/components/obligations/CreateAdjustmentDialog";
import { formatIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

// `field.message` on an `ApiFieldError` is English and meant for logs, not
// end users (see http.ts's doc comment) — only the codes this form can
// actually trigger from user input are mapped to Czech text here, mirroring
// RecurringChargesSection's FIELD_ERROR_MESSAGES.
const FIELD_ERROR_MESSAGES: Record<string, Record<string, string>> = {
  amountMinor: {
    // The backend uses one code for both "too small" and "too large" (the
    // same convention `domain::recurring_charge`/`domain::rental_contract`
    // already use for their own amount fields) — the message must read
    // correctly for either direction, not just assume zero/negative.
    out_of_range: "Zadejte kladnou částku, která nepřekračuje maximální povolenou výši.",
  },
  currencyCode: {
    must_match_contract_currency: "Měna úpravy musí odpovídat měně smlouvy.",
  },
  effectiveOn: {
    before_contract_start: "Datum účinnosti nesmí předcházet datu zahájení nájmu.",
  },
  reason: {
    required: "Zadejte důvod úpravy.",
    too_long: "Důvod je příliš dlouhý.",
  },
};

function describeAdjustmentError(error: unknown, fallback: string): string {
  if (!(error instanceof ApiRequestError)) {
    return fallback;
  }
  if (error.code === "contract_cancelled") {
    return "Na zrušenou smlouvu nelze úpravu přidat.";
  }
  if (error.code === "contract_not_found") {
    return "Smlouva nebyla nalezena.";
  }
  return fallback;
}

function extractAdjustmentFieldErrors(error: unknown): Record<string, string> | null {
  if (!(error instanceof ApiRequestError) || error.code !== "validation_failed" || !error.fields) {
    return null;
  }
  const mapped: Record<string, string> = {};
  for (const field of error.fields) {
    const message = FIELD_ERROR_MESSAGES[field.field]?.[field.code];
    if (message) {
      mapped[field.field] = message;
    }
  }
  return mapped;
}

function adjustmentRow(adjustment: Adjustment) {
  const isDebit = adjustment.kind === "debit";
  return (
    <li key={adjustment.id} className="flex flex-wrap items-center justify-between gap-2 border-b py-3 last:border-0">
      <div className="flex flex-col gap-1">
        <div className="flex items-center gap-2">
          <StatusBadge tone={isDebit ? "warning" : "positive"}>{isDebit ? "Debet" : "Kredit"}</StatusBadge>
          <span className="text-sm text-slate-500">{formatIsoDate(adjustment.effectiveOn)}</span>
        </div>
        <p className="text-sm text-slate-700">{adjustment.reason}</p>
      </div>
      <span className="text-sm font-medium text-slate-900">
        {isDebit ? "+" : "−"}
        {formatMoney(adjustment.amountMinor, adjustment.currencyCode)}
      </span>
    </li>
  );
}

export function AdjustmentsSection({
  contractId,
  currencyCode,
  contractStartsOn,
  canRecord,
}: {
  contractId: string;
  currencyCode: string;
  contractStartsOn: string;
  canRecord: boolean;
}) {
  const adjustmentsQuery = useAdjustments(contractId);
  const createAdjustment = useCreateAdjustment(contractId);

  const [showCreateDialog, setShowCreateDialog] = useState(false);
  const [createDialogKey, setCreateDialogKey] = useState(0);
  const [createError, setCreateError] = useState<string | null>(null);
  const [createFieldErrors, setCreateFieldErrors] = useState<Record<string, string> | null>(null);

  if (adjustmentsQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme úpravy…</p>;
  }

  if (adjustmentsQuery.isError) {
    return (
      <Alert tone="warning" title="Úpravy se nepodařilo načíst.">
        <button type="button" className="font-medium underline" onClick={() => void adjustmentsQuery.refetch()}>
          Zkusit znovu
        </button>
      </Alert>
    );
  }

  const adjustments = adjustmentsQuery.data.adjustments;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold text-slate-900">Jednorázové úpravy</h2>
          <p className="text-sm text-slate-500">
            Ruční jednorázový debet nebo kredit mimo pravidelné poplatky, např. pokuta nebo dobropis.
          </p>
        </div>
        {canRecord ? (
          <Button
            variant="secondary"
            onClick={() => {
              setCreateDialogKey((key) => key + 1);
              setCreateError(null);
              setCreateFieldErrors(null);
              setShowCreateDialog(true);
            }}
          >
            Přidat úpravu
          </Button>
        ) : null}
      </div>

      {adjustments.length === 0 ? (
        <EmptyState
          title="Zatím žádné úpravy"
          description="Jednorázové debety a kredity se zobrazí zde, jakmile nějaké přidáte."
        />
      ) : (
        <Card>
          <ul className="flex flex-col">{adjustments.map(adjustmentRow)}</ul>
        </Card>
      )}

      <CreateAdjustmentDialog
        key={createDialogKey}
        open={showCreateDialog}
        currencyCode={currencyCode}
        contractStartsOn={contractStartsOn}
        isSubmitting={createAdjustment.isPending}
        submitError={createError}
        fieldErrors={createFieldErrors}
        onCancel={() => setShowCreateDialog(false)}
        onSubmit={(input: CreateAdjustmentInput) => {
          setCreateError(null);
          setCreateFieldErrors(null);
          createAdjustment.mutate(input, {
            onSuccess: () => setShowCreateDialog(false),
            onError: (error) => {
              setCreateError(describeAdjustmentError(error, "Úpravu se nepodařilo uložit."));
              setCreateFieldErrors(extractAdjustmentFieldErrors(error));
            },
          });
        }}
      />
    </div>
  );
}
