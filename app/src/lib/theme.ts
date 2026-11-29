// Darstellung: hell, dunkel oder nach Systemeinstellung.

export type Theme = "system" | "light" | "dark";

export function loadTheme(): Theme {
  const fromHash = new URLSearchParams(location.hash.slice(1)).get("thema");
  const stored = fromHash ?? localStorage.getItem("darstellung");
  return stored === "light" || stored === "dark" ? stored : "system";
}

export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme;
  localStorage.setItem("darstellung", theme);
}
