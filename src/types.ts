export type Platform = "steam" | "ea" | "manual";
export type Language = "ru" | "en";
export interface Game {
  media_dir: string;
  platform: Platform;
}
export interface Settings {
  favorites: string[];
  language: Language;
  notifications: boolean;
  check_updates: boolean;
  game: Game | null;
  library_dir: string;
  backup_dir: string;
}
export interface Intro {
  id: string;
  title: string;
  season: number | null;
  size: number;
  imported_at: number;
  cover: string | null;
  available: boolean;
}
export interface Backup {
  id: string;
  sha256: string;
  size: number;
  created_at: number;
  origin: "factory" | "user" | "unknown";
  media_dir: string;
}
export interface Snapshot {
  bundled: string[];
  activities: {
    kind: "imported" | "installed" | "restored" | "removed" | "recovered";
    created_at: number;
  }[];
  settings: Settings;
  intros: Intro[];
  backups: Backup[];
  current_hash: string | null;
  current_error: string | null;
  running: boolean | null;
  pending: boolean;
}
export type Page =
  "home" | "library" | "catalog" | "packs" | "backups" | "settings" | "about";
export type ImportItem = {
  file: string;
  title?: string | null;
  error: { code: string } | null;
};
