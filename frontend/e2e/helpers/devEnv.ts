// Shared between playwright.config.ts's API webServer entry and
// provisionUser.ts: both MUST point at the exact same database, or
// provisioned users silently land somewhere the Playwright-started API
// never looks — see .env.development.example / compose.dev.yml for the
// matching development credentials this mirrors.
export const DEV_DATABASE_URL =
  "postgresql://tenant_dev:tenant_dev_password@127.0.0.1:5432/tenant_dev";
