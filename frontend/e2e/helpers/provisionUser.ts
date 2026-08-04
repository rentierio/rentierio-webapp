import { execFile } from "node:child_process";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const repoRoot = path.resolve(import.meta.dirname, "..", "..", "..");

// Hardcoded to match playwright.config.ts's API webServer exactly (which
// itself always overrides DATABASE_URL, ignoring any ambient value) —
// this must run against the very same database that API connects to, so
// an inherited `process.env.DATABASE_URL` must never be allowed to win.
const PROVISION_ENV = {
  ...process.env,
  APP_ENV: "development",
  DATABASE_URL: "postgresql://tenant_dev:tenant_dev_password@127.0.0.1:5432/tenant_dev",
};

/**
 * Runs the real `provision_user` administrative binary to create an
 * approved user and workspace — the same path an operator would use, so
 * this test exercises actual provisioning rather than inserting rows
 * directly into the database.
 */
export async function provisionUser(email: string, workspaceName: string): Promise<void> {
  await execFileAsync("cargo", ["run", "-p", "api", "--bin", "provision_user"], {
    cwd: repoRoot,
    env: { ...PROVISION_ENV, EMAIL: email, WORKSPACE_NAME: workspaceName },
    timeout: 60_000,
  });
}
