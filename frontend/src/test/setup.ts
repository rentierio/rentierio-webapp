import { afterEach } from "vitest";
import { cleanup } from "@testing-library/react";

import "@testing-library/jest-dom/vitest";

// @testing-library/react's automatic per-test cleanup relies on detecting a
// global `afterEach` (as Jest provides it). This project runs Vitest with
// `test.globals: false`, so that auto-registration never fires and DOM from
// one test leaks into the next unless cleanup is registered explicitly here.
afterEach(() => {
  cleanup();
});

// jsdom does not implement window.scrollTo, and TanStack Router calls it on
// every navigation — without a stub this logs a harmless but noisy
// "Not implemented" warning for every single navigation in every test.
window.scrollTo = () => {};
