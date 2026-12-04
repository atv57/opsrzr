"use strict";
(function () {
  const root = document.documentElement;
  const media = window.matchMedia("(prefers-color-scheme: light)");
  let choice = "system";
  try { choice = localStorage.getItem("opsrzr.theme") || "system"; } catch (_) {}
  const apply = () => { root.dataset.theme = choice === "system" ? (media.matches ? "light" : "dark") : choice; };
  media.addEventListener("change", () => { if (choice === "system") apply(); });
  window.setTheme = (next) => {
    choice = next;
    try { localStorage.setItem("opsrzr.theme", next); } catch (_) {}
    apply();
  };
  apply();
})();
