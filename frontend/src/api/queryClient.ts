import { QueryClient } from "@tanstack/react-query";

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      // A single retry is enough for a transient blip; no aggressive retry
      // loop and no refetch storm every time the window regains focus.
      retry: 1,
      refetchOnWindowFocus: false,
    },
  },
});
