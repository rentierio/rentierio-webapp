import { useEffect, useRef } from "react";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";

import { Button } from "@/components/ui/Button";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import type { BasicInfoValues } from "@/components/properties/wizard/wizardModel";
import { basicInfoSchema } from "@/components/properties/wizard/wizardSchemas";

export function StepBasicInfo({
  defaultValues,
  onNext,
  onCancel,
}: {
  defaultValues: BasicInfoValues;
  onNext: (values: BasicInfoValues) => void;
  onCancel: () => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const {
    register,
    handleSubmit,
    formState: { errors },
  } = useForm<BasicInfoValues>({
    resolver: zodResolver(basicInfoSchema),
    defaultValues,
  });

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  return (
    <form onSubmit={handleSubmit(onNext)} noValidate className="flex flex-col gap-6">
      <div>
        <h2 ref={headingRef} tabIndex={-1} className="text-lg font-semibold text-slate-900 outline-none">
          Základní informace
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Interní název pomáhá odlišit nemovitosti mezi sebou a nemusí odpovídat úřednímu názvu
          adresy — např. „Dům Křižíkova“, „Bytový dům Plzeňská“ nebo „Chata Beroun“.
        </p>
      </div>

      <fieldset className="flex flex-col gap-4">
        <legend className="sr-only">Základní informace o nemovitosti</legend>
        <TextInput
          label="Interní název nemovitosti"
          placeholder="Dům Křižíkova"
          autoComplete="off"
          hint={errors.name?.message}
          aria-invalid={errors.name ? true : undefined}
          {...register("name")}
        />
        <TextareaInput
          label="Poznámka (nepovinné)"
          hint={errors.note?.message}
          aria-invalid={errors.note ? true : undefined}
          {...register("note")}
        />
      </fieldset>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="ghost" onClick={onCancel}>
          Zrušit
        </Button>
        <Button type="submit">Pokračovat</Button>
      </div>
    </form>
  );
}
