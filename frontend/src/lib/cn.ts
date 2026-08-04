import { clsx, type ClassValue } from "clsx";

// Small class-name composition helper: lets primitives accept an optional
// `className` override without hand-rolling conditional string joins.
export function cn(...inputs: ClassValue[]): string {
  return clsx(inputs);
}
