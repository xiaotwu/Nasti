export type ThemePreference = "system" | "light" | "dark";

const key = "nasti.theme";
const query = matchMedia("(prefers-color-scheme: dark)");

function stored(): ThemePreference {
  const value = localStorage.getItem(key);
  return value === "light" || value === "dark" ? value : "system";
}

class Theme {
  preference = $state<ThemePreference>(stored());
  private systemDark = $state(query.matches);
  resolved = $derived<"light" | "dark">(this.preference === "system" ? (this.systemDark ? "dark" : "light") : this.preference);

  constructor() {
    query.addEventListener("change", event => { this.systemDark = event.matches; });
    $effect.root(() => {
      $effect(() => { document.documentElement.dataset.theme = this.resolved; });
    });
  }

  /** Preview only: show a theme without saving it (side-by-side comparison frames share storage). */
  preview(preference: ThemePreference): void {
    this.preference = preference;
  }

  set(preference: ThemePreference): void {
    this.preference = preference;
    if (preference === "system") localStorage.removeItem(key);
    else localStorage.setItem(key, preference);
  }
}

export const theme = new Theme();
