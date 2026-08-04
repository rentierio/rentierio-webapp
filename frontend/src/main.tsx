import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import "./styles/index.css";

function App() {
  return (
    <main className="flex min-h-screen items-center justify-center">
      <p className="text-slate-600">Rentierio frontend foundation</p>
    </main>
  );
}

const rootElement = document.getElementById("root");
if (!rootElement) {
  throw new Error("Root element #root not found in index.html");
}

createRoot(rootElement).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
