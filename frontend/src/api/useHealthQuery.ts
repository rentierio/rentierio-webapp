import { useQuery } from "@tanstack/react-query";

import { fetchHealth } from "@/api/health";

export function useHealthQuery() {
  return useQuery({
    queryKey: ["health"],
    queryFn: ({ signal }) => fetchHealth(signal),
  });
}
