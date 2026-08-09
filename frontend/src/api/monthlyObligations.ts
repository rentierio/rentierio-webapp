// No frontend UI currently generates or lists monthly obligations (the
// manual "Vygenerovat" flow was removed — see git history for
// `ObligationTimelineSection.tsx` — pending a real automatic replacement).
// `monthlyObligationKeys` stays because contract/charge mutations that the
// backend already invalidates obligations for (cancel, terminate, update,
// and recurring-charge create/supersede/end) still need to invalidate this
// query key, so the wiring is already correct whenever an obligations UI
// returns.
export const monthlyObligationKeys = {
  all: ["monthlyObligations"] as const,
  forContract: (contractId: string) =>
    [...monthlyObligationKeys.all, "contract", contractId] as const,
};
