import { useEffect, useRef, useState } from "react";

import { Link, useNavigate } from "@tanstack/react-router";

import { useAuth } from "@/auth/AuthContext";
import { Alert } from "@/components/ui/Alert";

type VerifyState = "verifying" | "success" | "error";

const TOKEN_FRAGMENT_PATTERN = /(?:^|&)token=([^&]+)/;

/**
 * Reads the magic-link token from the URL fragment, removes it from the
 * visible URL/history immediately, and returns it — the fragment is never
 * sent to the server, so this must happen entirely client-side, and must
 * happen before any other work so the token never lingers in browser
 * history even if verification is slow or fails.
 */
function extractAndClearTokenFragment(): string | null {
  const { hash } = window.location;
  const match = TOKEN_FRAGMENT_PATTERN.exec(hash.startsWith("#") ? hash.slice(1) : hash);

  window.history.replaceState(null, "", window.location.pathname + window.location.search);

  const capturedToken = match?.[1];
  if (!capturedToken) {
    return null;
  }

  try {
    return decodeURIComponent(capturedToken);
  } catch {
    // Malformed percent-encoding: treat exactly like "no token" rather
    // than letting the caller's effect reject and get stuck "verifying".
    return null;
  }
}

export function VerifyPage() {
  const navigate = useNavigate();
  const { completeMagicLinkLogin } = useAuth();
  const [state, setState] = useState<VerifyState>("verifying");
  const hasStarted = useRef(false);

  useEffect(() => {
    // StrictMode/dev double-invokes effects; the token must only ever be
    // read (and submitted) once, since it is single-use server-side.
    if (hasStarted.current) {
      return;
    }
    hasStarted.current = true;

    async function verify() {
      const token = extractAndClearTokenFragment();
      if (!token) {
        setState("error");
        return;
      }

      const success = await completeMagicLinkLogin(token);
      if (success) {
        setState("success");
        void navigate({ to: "/app" });
      } else {
        setState("error");
      }
    }

    void verify();
  }, [completeMagicLinkLogin, navigate]);

  return (
    <div className="mx-auto max-w-md px-4 py-16 sm:px-6">
      <h1 className="text-2xl font-semibold tracking-tight text-slate-900">Přihlašování</h1>

      <div className="mt-6">
        {state === "verifying" ? (
          <Alert tone="info">Ověřujeme váš přihlašovací odkaz…</Alert>
        ) : null}

        {state === "success" ? (
          <Alert tone="info">Přihlášení proběhlo úspěšně, přesměrováváme vás…</Alert>
        ) : null}

        {state === "error" ? (
          <>
            <Alert tone="warning">
              Přihlašovací odkaz je neplatný nebo již vypršel.
            </Alert>
            <p className="mt-4 text-sm text-slate-600">
              <Link to="/login" className="font-medium text-brand-600 hover:text-brand-700">
                Zpět na přihlášení
              </Link>
            </p>
          </>
        ) : null}
      </div>
    </div>
  );
}
