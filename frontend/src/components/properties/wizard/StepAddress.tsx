import { useEffect, useRef } from "react";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";

import { Button } from "@/components/ui/Button";
import { TextInput } from "@/components/ui/TextInput";
import type { AddressValues } from "@/components/properties/wizard/wizardModel";
import { addressSchema } from "@/components/properties/wizard/wizardSchemas";

export function StepAddress({
  defaultValues,
  onNext,
  onBack,
}: {
  defaultValues: AddressValues;
  onNext: (values: AddressValues) => void;
  onBack: (values: AddressValues) => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const {
    register,
    handleSubmit,
    getValues,
    formState: { errors },
  } = useForm<AddressValues>({
    resolver: zodResolver(addressSchema),
    defaultValues,
  });

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  return (
    <form onSubmit={handleSubmit(onNext)} noValidate className="flex flex-col gap-6">
      <div>
        <h2 ref={headingRef} tabIndex={-1} className="text-lg font-semibold text-slate-900 outline-none">
          Adresa
        </h2>
        <p className="mt-1 text-sm text-slate-600">Adresa fyzické nemovitosti.</p>
      </div>

      <fieldset className="grid gap-4 sm:grid-cols-2">
        <legend className="sr-only">Adresa nemovitosti</legend>
        <TextInput
          label="Ulice"
          autoComplete="address-line1"
          hint={errors.street?.message}
          aria-invalid={errors.street ? true : undefined}
          {...register("street")}
        />
        <TextInput
          label="Číslo popisné"
          autoComplete="off"
          hint={errors.houseNumber?.message}
          aria-invalid={errors.houseNumber ? true : undefined}
          {...register("houseNumber")}
        />
        <TextInput
          label="Doplňující adresa (nepovinné)"
          autoComplete="address-line2"
          className="sm:col-span-2"
          hint={errors.addressLine2?.message}
          aria-invalid={errors.addressLine2 ? true : undefined}
          {...register("addressLine2")}
        />
        <TextInput
          label="Město"
          autoComplete="address-level2"
          hint={errors.city?.message}
          aria-invalid={errors.city ? true : undefined}
          {...register("city")}
        />
        <TextInput
          label="PSČ"
          autoComplete="postal-code"
          hint={errors.postalCode?.message}
          aria-invalid={errors.postalCode ? true : undefined}
          {...register("postalCode")}
        />
        <TextInput
          label="Země (dvoupísmenný kód)"
          autoComplete="country"
          maxLength={2}
          hint={errors.countryCode?.message}
          aria-invalid={errors.countryCode ? true : undefined}
          {...register("countryCode")}
        />
      </fieldset>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={() => onBack(getValues())}>
          Zpět
        </Button>
        <Button type="submit">Pokračovat</Button>
      </div>
    </form>
  );
}
