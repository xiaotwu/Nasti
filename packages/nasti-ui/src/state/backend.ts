import type { Backend } from "../ipc/backend";

let current: Backend | null = null;

export function setBackend(backend: Backend): void { current = backend; }

export function backend(): Backend {
  if (!current) throw new Error("Backend used before connection");
  return current;
}
