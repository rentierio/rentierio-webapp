import { useNavigate } from "@tanstack/react-router";

import { ContractWizard } from "@/components/contracts/wizard/ContractWizard";

/** The standalone contract wizard, reached from `/app/contracts` — the unit
 * itself is chosen in the wizard's first step here (see
 * `NewUnitContractPage` for the unit-prescoped variant). */
export function NewContractPage() {
  const navigate = useNavigate();

  return (
    <ContractWizard
      onCancel={() => void navigate({ to: "/app/contracts" })}
      onCreated={(created) =>
        void navigate({ to: "/app/contracts/$contractId", params: { contractId: created.id } })
      }
    />
  );
}
