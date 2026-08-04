import path from "node:path";

import { defineConfig, devices } from "@playwright/test";

import { DEV_DATABASE_URL } from "./e2e/helpers/devEnv";

const rootDir = import.meta.dirname;
const repoRoot = path.resolve(rootDir, "..");

const FRONTEND_URL = "http://127.0.0.1:3000";
const API_URL = "http://127.0.0.1:8080";

// Same non-secret development credentials already committed in
// .env.development.example / compose.dev.yml / .github/workflows/ci.yml.
// The API never eagerly connects (see crates/db, `connect_lazy`), so
// PostgreSQL does not need to actually be running for /health — only for
// /ready, which these tests never depend on. DATABASE_URL is shared with
// e2e/helpers/provisionUser.ts — see e2e/helpers/devEnv.ts for why that
// must never drift.
const API_ENV = {
  APP_ENV: "development",
  DATABASE_URL: DEV_DATABASE_URL,
};

export default defineConfig({
  testDir: "./e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: "list",
  use: {
    baseURL: FRONTEND_URL,
    trace: "on-first-retry",
    // Opt-in only: lets a runner with its own pre-installed Chromium (e.g.
    // a self-hosted sandbox) point at it instead of Playwright downloading
    // a browser matching @playwright/test's pinned version. Unset in
    // ordinary CI/local use, where `playwright install chromium` already
    // provides the matching version.
    launchOptions: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH
      ? { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH }
      : {},
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"] },
    },
  ],
  webServer: [
    {
      // --bin is required: the api crate now also has a provision_user
      // binary (crates/api/src/bin/provision_user.rs), so `cargo run -p
      // api` alone is ambiguous and fails outright.
      command: "cargo run -p api --bin api",
      cwd: repoRoot,
      url: `${API_URL}/health`,
      env: API_ENV,
      reuseExistingServer: !process.env.CI,
      // Generous: a cold `cargo run` (no warm target/ cache) on a CI runner
      // is slower than a warm local build.
      timeout: 180_000,
    },
    {
      command: "pnpm run dev",
      cwd: rootDir,
      url: FRONTEND_URL,
      reuseExistingServer: !process.env.CI,
      timeout: 60_000,
    },
  ],
});
