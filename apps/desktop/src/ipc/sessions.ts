import {invoke} from "@tauri-apps/api/core";

export type Session = {
  id: string;
  status: "running" | "completed" | "interrupted";
  duration_ms: number;
  started_ms: number;
};

export function sessions(action: "list" | "start" | "stop", id?: string) {
  return invoke<Session[]>("sessions", {action, id});
}
