import { EmptyState } from "@/components/ui/EmptyState";

// Handover events, boundary meter readings, and the key ledger need the
// backend from roadmap Phase 10, which doesn't exist yet — see
// .agents/design/contract-detail/backend-spec.md. This tab only reserves
// its place in the tab bar until that lands.
export function ContractHandoverTab() {
  return (
    <EmptyState
      title="Zatím nedostupné"
      description="Evidence předání bytu, klíčů a předávacího protokolu přijde s další fází vývoje."
    />
  );
}
