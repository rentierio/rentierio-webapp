// Same-origin path the frontend calls for backend requests. During Vite
// development this is proxied to the real Rust API (see vite.config.ts,
// which strips the `/api` prefix). A future infrastructure repository
// provides the equivalent same-origin behavior in staging/production via a
// reverse proxy — this must never become a hardcoded API hostname.
export const API_BASE_PATH: string = import.meta.env.VITE_API_BASE_PATH || "/api";
