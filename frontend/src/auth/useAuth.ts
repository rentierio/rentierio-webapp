import { useContext } from "react";

import { AuthContext } from "@/auth/context";
import type { AuthContextValue } from "@/auth/context";

/** Split from `AuthContext.tsx` so that file exports only the
 * `AuthProvider` component (see `@/auth/context`'s doc comment for why). */
export function useAuth(): AuthContextValue {
  const context = useContext(AuthContext);
  if (!context) {
    throw new Error("useAuth must be used within an AuthProvider");
  }
  return context;
}
