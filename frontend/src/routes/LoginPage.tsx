import { useState } from "react";
import type { FormEvent } from "react";

import { Link } from "@tanstack/react-router";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { TextInput } from "@/components/ui/TextInput";

export function LoginPage() {
  const [email, setEmail] = useState("");
  const [submitted, setSubmitted] = useState(false);

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    // Presentation only: no request is sent and nothing is stored anywhere.
    // Real passwordless login lands in a dedicated future PR.
    setSubmitted(true);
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
        Rentierio bude používat přihlášení bez hesla — na zadaný e-mail přijde
        jednorázový přihlašovací odkaz. Tato funkce ještě není aktivní, tato
        stránka je pouze náhledem budoucího rozhraní.
      </p>

      <form
        className="mt-6 flex flex-col gap-4"
        onSubmit={handleSubmit}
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
        />
        <Button type="submit">Odeslat přihlašovací odkaz</Button>
      </form>

      {submitted ? (
        <div className="mt-6">
          <Alert tone="info" title="Přihlašování zatím není aktivní">
            Přihlašování bude zpřístupněno v další fázi vývoje. Nic nebylo
            odesláno ani uloženo.
          </Alert>
        </div>
      ) : null}
    </div>
  );
}
