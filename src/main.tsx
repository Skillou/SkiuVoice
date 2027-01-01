import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/rubik";
import "./styles.css";
import { App } from "./App";
import { applyTheme, prefs } from "./lib/prefs";

// Avant le premier rendu, pour éviter un flash du mauvais thème.
applyTheme(prefs.theme());

// En application installée, on masque les comportements « page web ».
if (!import.meta.env.DEV) {
  window.addEventListener("contextmenu", (e) => e.preventDefault());
  window.addEventListener("keydown", (e) => {
    const k = e.key.toLowerCase();
    if (k === "f5" || k === "f7" || ((e.ctrlKey || e.metaKey) && ["r", "p", "f", "g", "u", "j"].includes(k))) e.preventDefault();
  });
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
