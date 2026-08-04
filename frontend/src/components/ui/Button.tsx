import { forwardRef } from "react";
import type { ButtonHTMLAttributes } from "react";

import { buttonClasses, type ButtonVariant } from "@/components/ui/buttonVariants";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(
  function Button({ variant = "primary", className, ...props }, ref) {
    return (
      <button ref={ref} className={buttonClasses(variant, className)} {...props} />
    );
  },
);
