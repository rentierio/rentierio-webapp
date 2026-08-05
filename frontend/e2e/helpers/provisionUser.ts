import { execFile } from "node:child_process";
import path from "node:path";
import { promisify } from "node:util";

import { DEV_DATABASE_URL } from "./devEnv";

const execFileAsync = promisify(execFile);

const repoRoot = path.resolve(import.meta.dirname, "..", "..", "..");

// DATABASE_URL must match playwright.config.ts's API webServer exactly
// (which itself always overrides DATABASE_URL, ignoring any ambient
// value) — an inherited `process.env.DATABASE_URL` must never be allowed
// to win, or this would provision users into a database the API never
// reads from.
const PROVISION_ENV = {
  ...process.env,
  APP_ENV: "development",
  DATABASE_URL: DEV_DATABASE_URL,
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
