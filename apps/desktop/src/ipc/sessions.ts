import {invoke} from "@tauri-apps/api/core";

export type Session = {
  id: string;
  title: string;
  notes: string;
  tags: string;
  starred: boolean;
  transcript: string;
  status: "running" | "completed" | "interrupted";
  duration_ms: number;
  started_ms: number;
};

export function sessions(action: "list" | "start" | "stop", id?: string, mic = false, system = false, live = false, language = "", input = "") {
  return invoke<Session[]>("sessions", {action, id, mic, system, live, language, input});
}
