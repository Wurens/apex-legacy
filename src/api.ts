import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Snapshot } from "./types";
export const desktop = isTauri();
export function command<T>(
  name: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (!desktop) return Promise.reject({ code: "platform" });
  return invoke<T>(name, args);
}
export const emptySnapshot: Snapshot = {
  bundled: [],
  activities: [],
  settings: {
    favorites: [],
    language: "ru",
    notifications: true,
    check_updates: false,
    game: null,
    library_dir: "",
    backup_dir: "",
  },
  intros: [],
  backups: [],
  current_hash: null,
  current_error: null,
  running: null,
  pending: false,
};
