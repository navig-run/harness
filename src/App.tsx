import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  IconBox,
  IconLayers,
  IconPlug,
  IconSearch,
  IconSliders,
  IconWindows,
} from "./components/Icons";
import { ConnectionForm } from "./components/ConnectionForm";
import { Switcher } from "./components/Switcher";
import { ConnectionsView } from "./views/ConnectionsView";
import { ProfilesView } from "./views/ProfilesView";
import { WindowsView } from "./views/WindowsView";
import { PacksView } from "./views/PacksView";
import { SettingsView } from "./views/SettingsView";
import { api } from "./lib/api";
import { routeShortcut } from "./lib/hotkeys";
import { useManager } from "./lib/useApp";
import type { Connection, ConnectionInput } from "./lib/types";
import type { SwitcherItem } from "./lib/ui";
import { KIND_LABEL } from "./lib/ui";

type View = "connections" | "profiles" | "windows" | "packs" | "settings";

const VIEWS: { id: View; label: string; icon: ReactNode; hint: string }[] = [
  { id: "connections", label: "Connections", icon: <IconPlug />, hint: "Endpoints, ownership and health" },
  { id: "profiles", label: "Profiles", icon: <IconLayers />, hint: "Installed DSH profiles and managed ones" },
  { id: "windows", label: "Windows", icon: <IconWindows />, hint: "Open windows and supervised processes" },
  { id: "packs", label: "Pack", icon: <IconBox />, hint: "Optional NAVIG plugin distribution" },
  { id: "settings", label: "Settings", icon: <IconSliders />, hint: "Lifecycle, timing, diagnostics" },
];

export default function App() {
  const manager = useManager();
  const { state, report, loading, error, busy, act, notify, toasts, dismiss } = manager;
  const [view, setView] = useState<View>("connections");
  const [selected, setSelected] = useState<string | null>(null);
  const [editing, setEditing] = useState<Connection | null>(null);
  const [adding, setAdding] = useState(false);
  const [switcher, setSwitcher] = useState(false);

  const connections = state?.connections ?? [];
  const selectedConnection =
    connections.find((connection) => connection.id === selected) ?? connections[0] ?? null;

  const openWindowFor = useCallback(
    async (connection: Connection | null) => {
      if (!connection) {
        notify("info", "Add a connection first.");
        return;
      }
      await act(`open:${connection.id}`, () => api.openWindow(connection.id), {
        success: "Window opened",
      });
    },
    [act, notify],
  );

  const submitConnection = useCallback(
    async (input: ConnectionInput) => {
      await act(
        "saveConnection",
        async () => {
          const saved = await api.saveConnection(input);
          setEditing(null);
          setAdding(false);
          setSelected(saved.id);
          return saved;
        },
        { success: input.id ? "Connection saved" : "Connection added", reload: "full" },
      );
    },
    [act],
  );

  const pickSwitcherItem = useCallback(
    (item: SwitcherItem) => {
      setSwitcher(false);
      if (item.kind === "connection") {
        const connection = connections.find((candidate) => candidate.id === item.id.replace(/^connection:/, ""));
        if (connection) {
          setView("connections");
          setSelected(connection.id);
          void openWindowFor(connection);
        }
        return;
      }
      if (item.kind === "window") {
        const windowId = item.id.replace(/^window:/, "");
        void act(`focus:${windowId}`, () => api.focusWindow(windowId), { reload: "state" });
        return;
      }
      const name = item.id.replace(/^profile:/, "");
      setView("profiles");
      setSwitcher(false);
      notify("info", `Profile ${name} — start it from the Profiles table.`);
    },
    [act, connections, notify, openWindowFor],
  );

  // Window-scoped shortcuts. DSH windows keep their own keys; nothing is registered globally except
  // the optional hotkey the backend owns. The routing rule is a pure function so it can be tested.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const action = routeShortcut(event, connections, selectedConnection);
      switch (action.type) {
        case "switcher":
          event.preventDefault();
          setSwitcher((open) => !open);
          return;
        case "newWindow":
          event.preventDefault();
          void openWindowFor(action.connection);
          return;
        case "hideManager":
          event.preventDefault();
          void act("hide", () => api.hideManager());
          return;
        case "reloadManager":
          event.preventDefault();
          void api.reloadManager().catch(() => window.location.reload());
          return;
        case "focusWindow":
          if (!action.connection) return;
          event.preventDefault();
          setView("connections");
          setSelected(action.connection.id);
          void openWindowFor(action.connection);
          return;
        default:
          return;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [act, connections, openWindowFor, selectedConnection]);

  const status = useMemo(() => {
    const running = report?.running?.length ?? 0;
    const windows = state?.windows.length ?? 0;
    return { running, windows };
  }, [report, state]);

  if (loading) {
    return (
      <div className="app app--boot">
        <div className="spin" aria-label="Loading" />
        <p className="muted">Reading DSH profiles and connections…</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="app app--boot">
        <div className="banner" data-tone="bad">
          <div>
            <strong>The backend did not answer.</strong>
            <div className="mono">{error.message}</div>
            {error.details?.length ? (
              <ul className="pack-notes">
                {error.details.map((detail) => (
                  <li key={detail}>{detail}</li>
                ))}
              </ul>
            ) : null}
          </div>
        </div>
        <button className="btn btn--primary" onClick={() => void manager.refresh()}>
          Try again
        </button>
      </div>
    );
  }

  const active = VIEWS.find((item) => item.id === view) ?? VIEWS[0];

  return (
    <div className="app">
      <nav className="rail" aria-label="Sections">
        <div className="rail__brand" title="NAVIG Harness">
          <span className="rail__mark">[ ]</span>
        </div>
        {VIEWS.map((item) => (
          <button
            key={item.id}
            className={`rail__btn${view === item.id ? " rail__btn--active" : ""}`}
            onClick={() => setView(item.id)}
            title={`${item.label} — ${item.hint}`}
            aria-current={view === item.id}
          >
            {item.icon}
            {item.id === "windows" && status.windows > 0 ? (
              <span className="rail__badge">{status.windows}</span>
            ) : null}
            {item.id === "connections" && connections.length > 0 ? (
              <span className="rail__badge">{connections.length}</span>
            ) : null}
          </button>
        ))}
        <div className="rail__spacer" />
        <button className="rail__btn" onClick={() => setSwitcher(true)} title="Quick switcher (Ctrl+K)">
          <IconSearch />
        </button>
      </nav>

      <main className="main">
        <header className="topbar">
          <div>
            <div className="topbar__title">{active.label}</div>
            <div className="topbar__sub">{active.hint}</div>
          </div>
          <div className="topbar__actions">
            <button className="btn" onClick={() => setSwitcher(true)}>
              <IconSearch /> Switch <span className="kbd">Ctrl K</span>
            </button>
            {view === "connections" ? (
              <button className="btn btn--primary" onClick={() => setAdding(true)}>
                Add connection
              </button>
            ) : null}
            {view === "profiles" ? (
              <button className="btn" onClick={() => void manager.refresh()}>
                Refresh
              </button>
            ) : null}
          </div>
        </header>

        {view === "connections" ? (
          <ConnectionsView
            manager={manager}
            selectedId={selectedConnection?.id ?? null}
            onSelect={setSelected}
            onEdit={setEditing}
            onAdd={() => setAdding(true)}
          />
        ) : null}
        {view === "profiles" ? <ProfilesView manager={manager} /> : null}
        {view === "windows" ? <WindowsView manager={manager} /> : null}
        {view === "packs" ? <PacksView manager={manager} onOpenProfiles={() => setView("profiles")} /> : null}
        {view === "settings" ? <SettingsView manager={manager} /> : null}

        <footer className="statusbar">
          <span className="statusbar__item">
            {report?.dsh ? `dsh ${report.dsh.version ?? "unknown"}` : "dsh not found"}
          </span>
          <span className="statusbar__item">
            {selectedConnection
              ? `${KIND_LABEL[selectedConnection.kind]} · ${selectedConnection.health.state}`
              : "no connection selected"}
          </span>
          <span className="statusbar__item">
            {status.running} supervised · {status.windows} window{status.windows === 1 ? "" : "s"}
          </span>
          <span className="statusbar__item statusbar__item--end mono">
            {busy ? `${busy}…` : `v${report?.version ?? "0.0.0"}`}
          </span>
        </footer>
      </main>

      {switcher ? (
        <Switcher
          sources={{ connections, profiles: report?.profiles ?? [], windows: state?.windows ?? [] }}
          onPick={pickSwitcherItem}
          onClose={() => setSwitcher(false)}
        />
      ) : null}

      {adding || editing ? (
        <ConnectionForm
          initial={editing}
          profiles={report?.profiles ?? []}
          defaultProfile={report?.profiles.find((profile) => profile.managed)?.name ?? null}
          busy={busy === "saveConnection"}
          onClose={() => {
            setAdding(false);
            setEditing(null);
          }}
          onSubmit={(input) => void submitConnection(input)}
        />
      ) : null}

      <div className="toasts">
        {toasts.map((toast) => (
          <button
            key={toast.id}
            className={`toast${toast.tone === "error" ? " toast--error" : toast.tone === "ok" ? " toast--ok" : ""}`}
            onClick={() => dismiss(toast.id)}
          >
            {toast.text}
          </button>
        ))}
      </div>
    </div>
  );
}
