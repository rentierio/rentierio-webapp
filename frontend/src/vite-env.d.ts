/// <reference types="vite/client" />

interface ImportMetaEnv {
  /**
   * Same-origin path prefix the frontend calls for backend requests.
   * Defaults to `/api`; see frontend/src/api/config.ts. All `VITE_*`
   * variables are public in the built bundle — never put a secret here.
   */
  readonly VITE_API_BASE_PATH?: string;
}
