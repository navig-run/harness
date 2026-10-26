/** Thin typed wrappers over the IPC surface. Every call is reachable from the manager window only. */
import { invoke } from "@tauri-apps/api/core";
import type {
  ApiError,
  AppState,
  BootstrapReport,
  Connection,
  ConnectionInput,
  DiscoveredInstance,
  HealthStatus,
  PackActionResult,
  PackOverview,
  ProfileSummary,
  RunningInfo,
  Settings,
  WindowRecord,
} from "./types";
import { isApiError } from "./types";

export class IpcError extends Error {
  code: string;
  details: string[];
  constructor(error: ApiError) {
    super(error.message);
    this.code = error.code;
    this.details = error.details ?? [];
  }
}

/** Normalise a rejected command into an IpcError with a stable code. */
export function toIpcError(error: unknown): IpcError {
  if (error instanceof IpcError) return error;
  if (isApiError(error)) return new IpcError(error);
  if (typeof error === "string") {
    return new IpcError({ code: "ipc", message: error });
  }
  return new IpcError({ code: "ipc", message: "The desktop backend did not answer." });
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw toIpcError(error);
  }
}

export const api = {
  bootstrap: () => call<BootstrapReport>("bootstrap"),
  getState: () => call<AppState>("get_state"),
  listProfiles: () => call<ProfileSummary[]>("list_profiles"),
  createProfile: (name: string) => call<ProfileSummary>("create_profile", { name }),
  revealProfile: (name: string) => call<string>("reveal_profile", { name }),
  saveConnection: (input: ConnectionInput) =>
    call<Connection>("save_connection", { input }),
  duplicateConnection: (id: string) => call<Connection>("duplicate_connection", { id }),
  deleteConnection: (id: string) => call<void>("delete_connection", { id }),
  setDefault: (id: string | null) => call<void>("set_default", { id }),
  toggleFavorite: (id: string) => call<Connection>("toggle_favorite", { id }),
  testConnection: (id: string) => call<HealthStatus>("test_connection", { id }),
  discoverInstances: () => call<DiscoveredInstance[]>("discover_instances"),
  connect: (id: string) => call<RunningInfo>("connect", { id }),
  disconnect: (id: string) => call<void>("disconnect", { id }),
  /** Returns false when the process is not owned by this app, which is never killed. */
  stopManaged: (id: string) => call<boolean>("stop_managed", { id }),
  openWindow: (id: string) => call<WindowRecord>("open_window", { id }),
  closeWindow: (windowId: string) => call<void>("close_window", { windowId }),
  focusWindow: (windowId: string) => call<void>("focus_window", { windowId }),
  reloadWindow: (windowId: string) => call<void>("reload_window", { windowId }),
  listWindows: () => call<WindowRecord[]>("list_windows"),
  connectionLogs: (id: string) => call<string[]>("connection_logs", { id }),
  updateSettings: (settings: Settings) => call<Settings>("update_settings", { settings }),
  openDataDir: () => call<string>("open_data_dir"),
  appInfo: () =>
    call<{
      appVersion: string;
      dataDir: string;
      dshHome: string;
      profilesRoot: string;
      dsh: { node: string; bin: string; version?: string | null; home: string } | null;
      dshError: string | null;
      supervised: string[];
    }>("app_info"),
  packOverview: (profile: string) => call<PackOverview>("pack_overview", { profile }),
  installPackEntry: (profile: string, name: string) =>
    call<PackActionResult>("install_pack_entry", { profile, name }),
  removePackEntry: (profile: string, name: string) =>
    call<PackActionResult>("remove_pack_entry", { profile, name }),
  applyPack: (profile: string) =>
    call<PackActionResult[]>("apply_pack", { profile }),
  exportPack: () => call<string>("export_pack"),
  hideManager: () => call<void>("hide_manager"),
  reloadManager: () => call<void>("reload_manager"),
};
