import { isTauri } from "@tauri-apps/api/core";
import type { Backend } from "./backend";

export async function connectBackend(): Promise<Backend> {
  if (isTauri()) return (await import("./desktop")).desktopBackend();
  return (await import("./preview")).previewBackend();
}
