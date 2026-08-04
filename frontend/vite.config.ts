import path from "node:path";

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const rootDir = import.meta.dirname;

// Development proxy: the frontend always calls same-origin `/api/*`, and
// Vite forwards it to the real Rust API on 127.0.0.1:8080, stripping the
// `/api` prefix so `/api/health` reaches the API's `/health`. This avoids
// both CORS configuration and any hardcoded API hostname. A future
// infrastructure repository provides the equivalent same-origin behavior
// in staging/production via a reverse proxy.
const API_PROXY_TARGET = "http://127.0.0.1:8080";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": path.resolve(rootDir, "./src"),
    },
  },
  server: {
    host: "127.0.0.1",
    port: 3000,
    strictPort: true,
    proxy: {
      "/api": {
        target: API_PROXY_TARGET,
        changeOrigin: true,
        rewrite: (requestPath) => requestPath.replace(/^\/api/, ""),
      },
    },
  },
});
