// Apply a theme the visitor picked before first paint; otherwise the page follows the system.
try {
  const preference = localStorage.getItem("nasti-site-theme");
  if (preference === "dark" || preference === "light") document.documentElement.dataset.theme = preference;
} catch { /* Storage unavailable: follow the system theme. */ }
