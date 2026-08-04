import path from "node:path";

import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

const rootDir = import.meta.dirname;

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      "@": path.resolve(rootDir, "./src"),
    },
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    css: true,
    restoreMocks: true,
    exclude: ["node_modules", "e2e", "dist"],
    // No test files exist yet this early in the frontend build-out; real
    // tests land in a later commit. Without this, `vitest run` (and
    // `task frontend:test`) fails on a repository state that is otherwise
    // valid and buildable.
    passWithNoTests: true,
  },
});
