import { EmptyState } from "@/components/ui/EmptyState";

// Generating and tracking contract documents (nájemní smlouva, dodatky)
// needs the document-template/generation backend from roadmap Phase 8,
// which doesn't exist yet — see .agents/design/contract-detail/backend-spec.md.
// This tab only reserves its place in the tab bar until that lands; it
// deliberately shows no data, wizard, or action that would imply a
// capability that isn't real yet.
export function ContractDocumentsTab() {
  return (
    <EmptyState
      title="Zatím nedostupné"
      description="Generování a evidence smluvních dokumentů (nájemní smlouva, dodatky) přijde s další fází vývoje."
    />
  );
}
