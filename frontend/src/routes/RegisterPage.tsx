import { useState } from "react";
import type { FormEvent } from "react";

import { Link } from "@tanstack/react-router";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { TextInput } from "@/components/ui/TextInput";

export function RegisterPage() {
  const [email, setEmail] = useState("");
  const [intendedUse, setIntendedUse] = useState("");
  const [note, setNote] = useState("");
  const [submitted, setSubmitted] = useState(false);

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    // Presentation only: no request is sent and nothing is stored anywhere.
    // Real test-access requests land in a dedicated future PR.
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
        Testovací přístup
      </h1>
      <p className="mt-2 text-sm text-slate-600">
        Rentierio je aktuálně v soukromém testování. Vybraní externí uživatelé
        budou moci později požádat o testovací přístup. Registrace ani
        odeslání této žádosti zatím nejsou aktivní — zadané údaje se nikam
        neodesílají ani neukládají.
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
        <TextInput
          label="Zamýšlené využití"
          name="intended-use"
          value={intendedUse}
          onChange={(event) => setIntendedUse(event.target.value)}
          placeholder="Např. správa vlastních bytů"
        />
        <TextInput
          label="Poznámka (nepovinné)"
          name="note"
          value={note}
          onChange={(event) => setNote(event.target.value)}
        />
        <Button type="submit">Odeslat žádost</Button>
      </form>

      {submitted ? (
        <div className="mt-6">
          <Alert tone="info" title="Žádosti zatím nejsou aktivní">
            Registrace a žádosti o testovací přístup budou zpřístupněny v
            další fázi vývoje. Nic nebylo odesláno ani uloženo.
          </Alert>
        </div>
      ) : null}

      <p className="mt-6 text-sm text-slate-500">
        Už máte přístup?{" "}
        <Link
          to="/login"
          className="font-medium text-brand-600 hover:text-brand-700"
        >
          Přihlásit se
        </Link>
      </p>
    </div>
  );
}
