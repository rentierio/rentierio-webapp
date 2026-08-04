import { useQuery } from "@tanstack/react-query";

import { fetchHealth } from "@/api/health";

export function useHealthQuery() {
  return useQuery({
    queryKey: ["health"],
    queryFn: ({ signal }) => fetchHealth(signal),
    // TanStack Query's default networkMode ("online") pauses the query
    // entirely while the browser reports itself offline, which would leave
    // the status badge stuck on "checking" forever instead of ever
    // reaching "unavailable". "always" makes the request attempt (and its
    // own timeout in fetchHealth) the only thing that decides the result.
    networkMode: "always",
  });
}
