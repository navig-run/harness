/** Pure presentation logic. Kept free of React so it can be unit tested directly. */
import type {
  Connection,
  ConnectionKind,
  HealthState,
  HealthStatus,
  ProfileSummary,
  WindowRecord,
} from "./types";

export const KIND_LABEL: Record<ConnectionKind, string> = {
  localManaged: "Local managed",
  localExisting: "Local existing",
  remoteDirect: "Remote direct",
  remoteTunnel: "Remote tunnel",
};

export const KIND_HINT: Record<ConnectionKind, string> = {
  localManaged: "NAVIG Harness starts this DSH profile and owns its process.",
  localExisting: "Attach to a DSH instance that is already running on this machine.",
  remoteDirect: "Connect straight to an HTTP(S) endpoint you configure.",
  remoteTunnel: "Connect through a tunnel, VPN or proxy you already trust.",
};

export const HEALTH_LABEL: Record<HealthState, string> = {
  unknown: "Not tested",
  connected: "Connected",
  authRequired: "Sign-in required",
  incompatible: "Not a DSH web UI",
  blocked: "Refused",
  tlsError: "TLS error",
  offline: "Offline",
  timeout: "Timed out",
  stopped: "Stopped",
};

export const HEALTH_TONE: Record<HealthState, "ok" | "warn" | "bad" | "idle"> = {
  unknown: "idle",
  connected: "ok",
  authRequired: "warn",
  incompatible: "bad",
  blocked: "bad",
  tlsError: "bad",
  offline: "bad",
  timeout: "bad",
  stopped: "idle",
};

export function healthLabel(health: HealthStatus | undefined): string {
  if (!health) return HEALTH_LABEL.unknown;
  return HEALTH_LABEL[health.state] ?? HEALTH_LABEL.unknown;
}

/** A connection is "live" when the app is willing to show it in a window right now. */
export function isLive(connection: Connection): boolean {
  return connection.health.state === "connected" || connection.health.state === "authRequired";
}

export function needsAttention(connection: Connection): boolean {
  const state = connection.health.state;
  return state !== "unknown" && state !== "connected" && state !== "stopped";
}

/** Favourites first, then name — a stable order the list can rely on. */
export function sortConnections(connections: Connection[]): Connection[] {
  return [...connections].sort((a, b) => {
    if (a.favorite !== b.favorite) return a.favorite ? -1 : 1;
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  });
}

/**
 * Subsequence scoring used by the Quick Switcher: the query characters must appear in order.
 * Consecutive matches and word starts score higher; a miss returns -1.
 */
export function fuzzyScore(query: string, text: string): number {
  const needle = query.trim().toLowerCase();
  const haystack = text.toLowerCase();
  if (!needle) return 0;
  let score = 0;
  let index = 0;
  let streak = 0;
  let lastMatch = -2;
  for (const character of needle) {
    const found = haystack.indexOf(character, index);
    if (found === -1) return -1;
    streak = found === lastMatch + 1 ? streak + 1 : 0;
    score += 2 + streak * 3;
    if (found === 0 || /[\s\-_/.]/.test(haystack[found - 1] ?? "")) score += 6;
    if (found - index > 0) score -= Math.min(4, found - index);
    lastMatch = found;
    index = found + 1;
  }
  // Prefer shorter texts when the score is close.
  return score - Math.floor(haystack.length / 12);
}

export interface SwitcherItem {
  id: string;
  kind: "connection" | "profile" | "window";
  title: string;
  subtitle: string;
  meta?: string;
  favorite: boolean;
  score: number;
}

export function buildSwitcherItems(
  query: string,
  connections: Connection[],
  profiles: ProfileSummary[],
  windows: WindowRecord[],
): SwitcherItem[] {
  const connectionName = (id: string) =>
    connections.find((connection) => connection.id === id)?.name ?? "Unknown connection";
  const items: SwitcherItem[] = [];

  const add = (
    item: Omit<SwitcherItem, "score">,
    haystacks: Array<string | null | undefined>,
  ) => {
    const score = query.trim()
      ? Math.max(
          ...haystacks
            .filter((value): value is string => Boolean(value))
            .map((value) => fuzzyScore(query, value)),
        )
      : 0;
    if (query.trim() && score < 0) return;
    items.push({ ...item, score });
  };

  for (const connection of connections) {
    add(
      {
        id: `connection:${connection.id}`,
        kind: "connection",
        title: connection.name,
        subtitle: KIND_LABEL[connection.kind],
        meta: healthLabel(connection.health),
        favorite: connection.favorite,
      },
      [connection.name, connection.endpoint, connection.profile, ...connection.tags],
    );
  }

  for (const profile of profiles) {
    add(
      {
        id: `profile:${profile.name}`,
        kind: "profile",
        title: profile.name,
        subtitle: profile.webCapable ? "Web-capable DSH profile" : "Not web-capable",
        meta: profile.managed ? "managed" : undefined,
        favorite: false,
      },
      [profile.name],
    );
  }

  for (const window of windows) {
    add(
      {
        id: `window:${window.id}`,
        kind: "window",
        title: window.title,
        subtitle: `Window of ${connectionName(window.connectionId)}`,
        meta: window.label,
        favorite: false,
      },
      [window.title, window.label, connectionName(window.connectionId)],
    );
  }

  return items.sort((a, b) => {
    if (a.favorite !== b.favorite) return a.favorite ? -1 : 1;
    if (a.score !== b.score) return b.score - a.score;
    const order = { connection: 0, window: 1, profile: 2 } as const;
    if (order[a.kind] !== order[b.kind]) return order[a.kind] - order[b.kind];
    return a.title.localeCompare(b.title);
  });
}

/** "3 min ago" style text that never claims precision it does not have. */
export function formatAgo(at: number | null | undefined, now: number): string {
  if (!at) return "never";
  const seconds = Math.max(0, Math.round((now - at) / 1000));
  if (seconds < 45) return "just now";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  const days = Math.round(hours / 24);
  if (days < 30) return `${days} d ago`;
  return new Date(at).toLocaleDateString();
}

/**
 * What the UI may show for an endpoint. A one-time login token must never be rendered, logged or
 * persisted — it is stripped here even if a legacy record still carries one.
 */
export function displayEndpoint(endpoint: string | null | undefined): string {
  if (!endpoint) return "—";
  try {
    const url = new URL(endpoint);
    url.search = "";
    url.hash = "";
    url.username = "";
    url.password = "";
    return url.toString();
  } catch {
    return endpoint.replace(/\?.*$/, "").replace(/\/\/([^/@]+)@/, "//");
  }
}

export function shortPath(path: string, keep = 3): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  if (parts.length <= keep) return path;
  return `…\\${parts.slice(-keep).join("\\")}`;
}

/** Windows cannot bind the same port twice, so a managed connection needs a free one. */
export function validatePort(raw: string): string | null {
  if (!raw.trim()) return null;
  if (!/^\d+$/.test(raw.trim())) return "Use digits only, or leave it empty.";
  const port = Number(raw.trim());
  if (port < 1024 || port > 65535) return "Pick a port between 1024 and 65535.";
  return null;
}

export function validateConnectionDraft(draft: {
  name: string;
  kind: ConnectionKind;
  endpoint: string;
  profile: string | null;
}): string | null {
  if (!draft.name.trim()) return "Give the connection a name.";
  if (draft.name.trim().length > 80) return "Keep the name under 80 characters.";
  if (draft.kind === "localManaged") {
    if (!draft.profile) return "Choose a web-capable DSH profile to start.";
    return null;
  }
  if (!draft.endpoint.trim()) {
    return draft.kind === "localExisting"
      ? "Enter the address of the running instance, for example 127.0.0.1:3080."
      : "Enter the endpoint, for example https://dsh.example.com.";
  }
  return null;
}
