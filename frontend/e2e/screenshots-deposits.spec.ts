import path from "node:path";
import { mkdir } from "node:fs/promises";

import { test } from "@playwright/test";

const CONTRACT_ID = "aaaaaaaa-2222-4222-8222-222222222222";
const SCREENSHOT_DIR = path.resolve(import.meta.dirname, "../../docs/screenshots/pr-4-2");

test("deposit ledger on contract detail — desktop", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.route("**/api/auth/refresh", (route) => route.fulfill({ json: { accessToken: "test-token" } }));
  await page.route("**/api/auth/me", (route) => route.fulfill({ json: { user: { id: "11111111-1111-4111-8111-111111111111", email: "owner@example.test" }, workspace: { id: "22222222-2222-4222-8222-222222222222", name: "Moje nemovitosti", role: "owner" } } }));
  await page.route(`**/api/rental-contracts/${CONTRACT_ID}`, (route) => route.fulfill({ json: {
    id: CONTRACT_ID, propertyId: "88888888-8888-4888-8888-888888888888", propertyName: "Dům Křižíkova", unitId: "99999999-9999-4999-8999-999999999999", unitName: "Byt 1", contractNumber: "2027-001",
    status: "confirmed", temporalState: "active", startsOn: "2027-01-01", endsOn: null, terminatedOn: null,
    monthlyRentAmountMinor: 1_450_000, currencyCode: "CZK", paymentDueDay: 15, requiredDepositAmountMinor: 2_900_000, note: null,
    parties: [{ personId: "77777777-7777-4777-8777-777777777777", firstName: "Jan", lastName: "Novák", role: "tenant", isPrimaryContact: true, personStatus: "active" }],
    createdAt: "2027-01-01T00:00:00Z", updatedAt: "2027-01-01T00:00:00Z",
  } }));
  await page.route(`**/api/rental-contracts/${CONTRACT_ID}/deposit-transactions`, (route) => route.fulfill({ json: {
    requiredAmountMinor: 2_900_000, heldAmountMinor: 2_400_000, currencyCode: "CZK",
    transactions: [
      { id: "d1", contractId: CONTRACT_ID, kind: "receipt", amountMinor: 2_900_000, balanceEffectMinor: 2_900_000, currencyCode: "CZK", occurredOn: "2027-01-02", reason: null, reversesTransactionId: null, createdAt: "2027-01-02T10:00:00Z" },
      { id: "d2", contractId: CONTRACT_ID, kind: "deduction", amountMinor: 500_000, balanceEffectMinor: -500_000, currencyCode: "CZK", occurredOn: "2027-12-31", reason: "Poškozené dveře", reversesTransactionId: null, createdAt: "2027-12-31T10:00:00Z" },
    ],
  } }));
  // The shell (ContractDetailLayout) fetches this for the header's monthly
  // total regardless of which tab is open — stub it so this screenshot
  // doesn't render with the header's total silently missing.
  await page.route(`**/api/rental-contracts/${CONTRACT_ID}/recurring-charges`, (route) => route.fulfill({ json: { charges: [] } }));

  // The deposit ledger now lives on its own Kauce tab, not the default
  // Přehled tab the bare contract URL renders.
  await page.goto(`/app/contracts/${CONTRACT_ID}/kauce`);
  await page.getByRole("heading", { name: "Kauce" }).waitFor();
  await page.evaluate(() => document.fonts.ready);
  await mkdir(SCREENSHOT_DIR, { recursive: true });
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, "deposit-ledger-desktop.png"), fullPage: true });
});
