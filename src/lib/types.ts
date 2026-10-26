/** Wire types. These mirror the Rust DTOs (serde `rename_all = "camelCase"`) exactly. */

export type ConnectionKind =
  | "localManaged"
  | "localExisting"
  | "remoteDirect"
  | "remoteTunnel";

export type WindowBehavior = "focusExisting" | "newWindow";
export type CloseBehavior = "keepRunning" | "stopProcess";

export type HealthState =
  | "unknown"
  | "connected"
  | "authRequired"
  | "incompatible"
  | "blocked"
  | "tlsError"
  | "offline"
  | "timeout"
  | "stopped";

export interface HealthStatus {
  state: HealthState;
  checkedAt?: number | null;
  detail?: string | null;
}

export interface Connection {
  id: string;
  name: string;
  kind: ConnectionKind;
  endpoint?: string | null;
  profile?: string | null;
  preferredPort?: number | null;
  windowBehavior: WindowBehavior;
  closeBehavior: CloseBehavior;
  autoConnect: boolean;
  favorite: boolean;
  tags: string[];
  health: HealthStatus;
  lastConnectedAt?: number | null;
  lastPort?: number | null;
  createdAt: number;
  updatedAt: number;
}

export interface WindowRecord {
  id: string;
  label: string;
  connectionId: string;
  title: string;
  x?: number | null;
  y?: number | null;
  width?: number | null;
  height?: number | null;
  openedAt: number;
}

export interface Settings {
  restoreWindows: boolean;
  stablePorts: boolean;
  runInTray: boolean;
  stopOwnedOnExit: boolean;
  launchTimeoutMs: number;
  probeTimeoutMs: number;
  defaultConnectionId?: string | null;
  globalHotkey?: string | null;
}

export interface LegacyImport {
  source: string;
  importedAt: number;
  connectionId?: string | null;
  note?: string | null;
}

export interface AppState {
  schemaVersion: number;
  connections: Connection[];
  windows: WindowRecord[];
  settings: Settings;
  legacy?: LegacyImport | null;
}

export interface ProfileSummary {
  name: string;
  path: string;
  webCapable: boolean;
  bundles: string[];
  dependencies: number;
  managed: boolean;
  reserved: boolean;
  patchBytes: number;
  problem?: string | null;
}

export interface DshInstall {
  node: string;
  bin: string;
  version?: string | null;
  home: string;
}

export interface RunningInfo {
  connectionId: string;
  pid: number;
  port: number;
  url: string;
  startedAt: number;
}

export interface BootstrapReport {
  state: AppState;
  warnings: string[];
  dsh?: DshInstall | null;
  dshError?: string | null;
  profiles: ProfileSummary[];
  running: RunningInfo[];
  dataDir: string;
  version: string;
  dshHome: string;
}

export interface DiscoveredInstance {
  port: number;
  url: string;
  state: string;
  detail: string;
}

export interface ApiError {
  code: string;
  message: string;
  details?: string[];
}

export interface ConnectionInput {
  id?: string | null;
  name: string;
  kind: ConnectionKind;
  endpoint: string;
  profile?: string | null;
  preferredPort?: number | null;
  windowBehavior?: WindowBehavior;
  closeBehavior?: CloseBehavior;
  autoConnect?: boolean;
  favorite?: boolean;
  tags?: string[];
}

export const isApiError = (value: unknown): value is ApiError => {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Record<string, unknown>;
  return typeof candidate.code === "string" && typeof candidate.message === "string";
};

/** `missing` | `installed` | `otherVersion` on the Rust side; kept as a union for exhaustiveness. */
export type PackEntryState = "missing" | "installed" | "otherVersion";

export interface PackEntryStatus {
  name: string;
  version: string;
  source: string;
  required: boolean;
  license: string | null;
  redistributable: boolean;
  description: string;
  homepage: string | null;
  installed: boolean;
  installedVersion: string | null;
  state: PackEntryState;
}

export interface PackOverview {
  id: string;
  name: string;
  version: string;
  dshRange: string;
  description: string;
  notes: string[];
  dshVersion: string | null;
  compatible: boolean;
  profile: string;
  managedProfile: boolean;
  entries: PackEntryStatus[];
  warnings: string[];
}

export interface PackActionResult {
  name: string;
  installed: boolean;
  log: string;
}
