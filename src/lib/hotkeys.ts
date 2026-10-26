import type { Connection } from "./types";

/** The subset of a KeyboardEvent the router needs, so it can be unit tested without a DOM. */
export interface ShortcutInput {
  key: string;
  ctrlKey?: boolean;
  metaKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
}

export type ShortcutAction =
  | { type: "none" }
  | { type: "switcher" }
  | { type: "newWindow"; connection: Connection | null }
  /** Ctrl+1..9: favourite at that position, else the same position in the full list. */
  | { type: "focusWindow"; connection: Connection | null }
  | { type: "hideManager" }
  | { type: "reloadManager" };

/**
 * Manager-scoped shortcuts.
 *
 * These are deliberately *not* global: DSH webviews keep their own keys, and a global Ctrl+W or
 * Ctrl+1 would steal shortcuts from the agent UI the operator is actually typing into. Only the
 * optional show-manager hotkey is registered globally, by the backend.
 */
export function routeShortcut(
  input: ShortcutInput,
  connections: Connection[],
  current: Connection | null,
): ShortcutAction {
  const mod = Boolean(input.ctrlKey || input.metaKey);
  if (!mod) return { type: "none" };
  const key = input.key.toLowerCase();

  if (key === "k" && !input.shiftKey && !input.altKey) return { type: "switcher" };
  if (key === "n" && input.shiftKey) return { type: "newWindow", connection: current };
  if (input.altKey) return { type: "none" };
  if (key === "w") return { type: "hideManager" };
  if (key === "r") return { type: "reloadManager" };

  if (/^[1-9]$/.test(key)) {
    const index = Number(key) - 1;
    const favourites = connections.filter((connection) => connection.favorite);
    const pool = favourites.length ? favourites : connections;
    return { type: "focusWindow", connection: pool[index] ?? null };
  }

  return { type: "none" };
}
