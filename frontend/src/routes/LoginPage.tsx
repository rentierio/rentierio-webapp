import { useEffect, useState } from "react";
import type { FormEvent } from "react";

import { Link, useNavigate } from "@tanstack/react-router";

import { requestMagicLink } from "@/api/auth";
import { useAuth } from "@/auth/AuthContext";
import { Button } from "@/components/ui/Button";
import { TextInput } from "@/components/ui/TextInput";

// Deliberately permissive — this only decides whether to bother calling the
// backend at all; the backend is the actual source of truth for validity,
// and its response never reveals whether the address is approved.
const EMAIL_PATTERN = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

export function LoginPage() {
  const [email, setEmail] = useState("");
  const [validationError, setValidationError] = useState<string | null>(null);
  const [isSubmitting, setIsSubmitting] = useState(false);
  const navigate = useNavigate();
  const { status } = useAuth();

  useEffect(() => {
    if (status === "authenticated") {
      void navigate({ to: "/app" });
    }
  }, [status, navigate]);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();

    if (!EMAIL_PATTERN.test(email.trim())) {
      setValidationError("Zadejte prosím platnou e-mailovou adresu.");
      return;
    }
    setValidationError(null);
    setIsSubmitting(true);

    try {
      await requestMagicLink(email.trim());
    } finally {
      setIsSubmitting(false);
    }

    void navigate({ to: "/login/check-email" });
  }

  return (
    <div className="mx-auto max-w-md px-4 py-16 sm:px-6">
      <Link
        to="/"
        className="text-sm font-medium text-brand-600 hover:text-brand-700"
      >
        ← Zpět na úvodní stránku
      </Link>

      <h1 className="mt-6 text-2xl font-semibold tracking-tight text-slate-900">
        Přihlášení
      </h1>
      <p className="mt-2 text-sm text-slate-600">
        Zadejte svůj e-mail. Pokud je schválený, pošleme na něj jednorázový přihlašovací odkaz.
      </p>

      <form
        className="mt-6 flex flex-col gap-4"
        onSubmit={(event) => {
          void handleSubmit(event);
        }}
        noValidate
      >
        <TextInput
          label="E-mail"
          type="email"
          name="email"
          autoComplete="email"
          value={email}
          onChange={(event) => setEmail(event.target.value)}
          placeholder="vas@email.cz"
          hint={validationError ?? undefined}
          aria-invalid={validationError ? true : undefined}
        />
        <Button type="submit" disabled={isSubmitting}>
          {isSubmitting ? "Odesíláme…" : "Odeslat přihlašovací odkaz"}
        </Button>
      </form>
    </div>
  );
}
