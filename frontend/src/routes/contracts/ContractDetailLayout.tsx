import { Link, Outlet, useParams } from "@tanstack/react-router";

import { useContractDetail } from "@/api/useContractDetail";
import { useRecurringCharges } from "@/api/useRecurringCharges";
import { Alert } from "@/components/ui/Alert";
import { ContractDetailHeader } from "@/components/contracts/ContractDetailHeader";
import type { ContractTab } from "@/components/contracts/ContractTabBar";
import { ContractTabBar } from "@/components/contracts/ContractTabBar";
import { groupChargesByDefinition } from "@/components/recurringCharges/chargeCategoryOptions";
import { computeCurrentChargeTotals } from "@/lib/chargeTotals";
import { todayIsoDate } from "@/lib/date";

// The parent layout route for `/app/contracts/$contractId` and its seven tab
// children — renders the breadcrumb, title row, and tab bar once, so every
// tab shares the same page chrome via `<Outlet/>` instead of duplicating it.
export function ContractDetailLayout() {
  const { contractId } = useParams({ from: "/app/contracts/$contractId" });
  const contractQuery = useContractDetail(contractId);
  // Fetched at the shell level (not inside a tab) so the Poplatky tab's
  // count badge and the header's monthly total never flash in after the
  // tab bar has already rendered without them.
  const chargesQuery = useRecurringCharges(contractId);

  if (contractQuery.isPending) {
    return <p className="p-6 text-sm text-slate-500">Načítáme smlouvu…</p>;
  }

  if (contractQuery.isError) {
    const notFound = contractQuery.error.code === "contract_not_found";
    return (
      <div className="p-6">
        <Alert tone="warning" title={notFound ? "Tato smlouva nebyla nalezena." : "Smlouvu se nepodařilo načíst."}>
          <div className="flex items-center justify-between gap-4">
            <Link to="/app/contracts" className="font-medium underline">
              Zpět na seznam smluv
            </Link>
            {notFound ? null : (
              <button
                type="button"
                className="font-medium underline"
                onClick={() => void contractQuery.refetch()}
              >
                Zkusit znovu
              </button>
            )}
          </div>
        </Alert>
      </div>
    );
  }

  const contract = contractQuery.data;
  // Local date, not UTC — matches the same "today" the Poplatky tab's own
  // charge totals (RecurringChargesSection, ChargesSummaryCard) already
  // use, so the reported total can't disagree depending on which tab is
  // open during the UTC/local offset window (e.g. 00:00-01:00 in Prague).
  const totals = chargesQuery.data
    ? computeCurrentChargeTotals(contract, chargesQuery.data.charges, todayIsoDate())
    : undefined;
  const chargeDefinitionCount = chargesQuery.data
    ? groupChargesByDefinition(chargesQuery.data.charges).length
    : undefined;

  const tabs: ContractTab[] = [
    { label: "Přehled", to: "/app/contracts/$contractId", params: { contractId } },
    {
      label: "Poplatky",
      to: "/app/contracts/$contractId/poplatky",
      params: { contractId },
      count: chargeDefinitionCount,
    },
    { label: "Kauce", to: "/app/contracts/$contractId/kauce", params: { contractId } },
    {
      label: "Nájemníci",
      to: "/app/contracts/$contractId/najemnici",
      params: { contractId },
      count: contract.parties.length,
    },
    { label: "Dokumenty", to: "/app/contracts/$contractId/dokumenty", params: { contractId } },
    {
      label: "Předání a klíče",
      to: "/app/contracts/$contractId/predani-a-klice",
      params: { contractId },
    },
    {
      label: "Předpisy a platby",
      to: "/app/contracts/$contractId/predpisy-a-platby",
      params: { contractId },
    },
    { label: "Vyúčtování", planned: true },
  ];

  return (
    <div className="flex flex-col gap-6">
      {/* Flush against `AppLayout`'s own `<main>` padding (p-4 sm:p-6, see
          layouts/AppLayout.tsx), not a floating rounded card — per the
          design handoff's own "white, border-b border-slate-200" spec,
          this block spans edge to edge under the app header. */}
      <div className="-mx-4 -mt-4 border-b border-slate-200 bg-white sm:-mx-6 sm:-mt-6">
        <p className="px-6 pt-3.5 text-[13px] text-slate-500">
          {/* Plain text, not a link, per the design handoff — only the
              property and unit crumbs are links; "Smlouvy" is already one
              click away via the main nav's own "Smlouvy" item. */}
          Smlouvy ·{" "}
          <Link
            to="/app/properties/$propertyId"
            params={{ propertyId: contract.propertyId }}
            className="text-brand-600 hover:text-brand-700"
          >
            {contract.propertyName}
          </Link>{" "}
          ·{" "}
          <Link
            to="/app/units/$unitId"
            params={{ unitId: contract.unitId }}
            className="text-brand-600 hover:text-brand-700"
          >
            {contract.unitName}
          </Link>
        </p>
        <ContractDetailHeader contract={contract} totals={totals} />
        <ContractTabBar tabs={tabs} />
      </div>
      <Outlet />
    </div>
  );
}
