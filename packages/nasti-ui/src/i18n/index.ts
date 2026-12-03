// Two languages only. Call sites pass both strings so copy stays next to the component that uses it.
// Chinese is the default, as in v0.1.x; English only when chosen in Settings (stored as "en").
// The system language is deliberately ignored: inside the app bundle WebKit reports English only.
export type Language = "zh" | "en";

export const language: Language = localStorage.getItem("nasti.language") === "en" ? "en" : "zh";

export const t = (zh: string, en: string): string => (language === "zh" ? zh : en);
