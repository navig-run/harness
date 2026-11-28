import { useEffect, useState } from "react";
import {
  IconCopy,
  IconFolder,
  IconLink,
  IconPlay,
  IconPlus,
  IconRefresh,
  IconStar,
  IconStop,
  IconTerminal,
  IconTrash,
} from "../components/Icons";
import { Empty, HEALTH_HINT, Pill, StatusDot } from "../components/common";
import { api } from "../lib/api";
import type { Connection, ProfileSummary } from "../lib/types";
import type { Manager } from "../lib/useApp";
import { KIND_LABEL, displayEndpoint, formatAgo } from "../lib/ui";

export function ConnectionsView({
  manager,
  selectedId,
  onSelect,
  onEdit,
  onAdd,
}: {
  manager: Manager;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  onEdit: (connection: Connection) => void;
  onAdd: () => void;
}) {
  const { state, report, busy, act, notify } = manager;
  const connections = state?.connections ?? [];
  const selected = connections.find((item) => item.id === selectedId) ?? connections[0] ?? null;
  const running = new Set((report?.running ?? []).map((item) => item.connectionId));
  const [logs, setLogs] = useState<string[]>([]);
  const [logsFor, setLogsFor] = useState<string | null>(null);

  useEffect(() => {
    if (!selected || !running.has(selected.id)) {
      setLogs([]);
      setLogsFor(null);
      return;
    }
    let live = true;
    void api
      .connectionLogs(selected.id)
      .then((lines) => {
        if (!live) return;
        setLogs(lines);
        setLogsFor(selected.id);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [selected?.id, running, logsFor]);

  if (!state) return null;

  const isRunning = selected ? running.has(selected.id) : false;
  const profileName = selected?.profile ?? null;

  return (
    <div className="content content--split">
      <div className="list">
        <div className="list__header">
          <span>Connections</span>
          <button className="btn btn--icon" onClick={onAdd} aria-label="Add connection" title="Add connection">
            <IconPlus />
          </button>
        </div>
        {connections.length === 0 ? (
          <Empty
            icon={<IconLink />}
            title="No connections yet"
            hint="Add a local DSH profile to start, or point at an instance that is already running."
          >
            <button className="btn btn--primary" onClick={onAdd}>
              <IconPlus /> Add connection
            </button>
          </Empty>
        ) : (
          connections.map((connection) => (
            <button
              key={connection.id}
              className={`row${selected?.id === connection.id ? " row--active" : ""}`}
              onClick={() => onSelect(connection.id)}
            >
              <StatusDot health={connection.health} />
              <div className="row__main">
                <div className="row__name">
                  {connection.favorite ? <span className="star">★</span> : null}
                  {connection.name}
                </div>
                <div className="row__meta">
                  {running.has(connection.id) ? "running · " : ""}
                  {KIND_LABEL[connection.kind]} ·{" "}
                  {connection.endpoint ? displayEndpoint(connection.endpoint) : connection.profile}
                </div>
              </div>
              <div className="row__side mono">
                {state.settings.defaultConnectionId === connection.id ? "default" : ""}
              </div>
            </button>
          ))
        )}
      </div>

      <div className="detail">
        {!selected ? (
          <Empty title="Select a connection" hint="Its endpoint, ownership and diagnostics appear here." />
        ) : (
          <>
            <div className="detail__head">
              <div>
                <div className="detail__title">
                  {selected.name}
                  {state.settings.defaultConnectionId === selected.id ? (
                    <Pill tone="accent">default</Pill>
                  ) : null}
                  {isRunning ? <Pill tone="ok">running</Pill> : null}
                </div>
                <div className="detail__sub mono">
                  {selected.kind === "localManaged"
                    ? `profile ${profileName ?? "—"}${selected.lastPort ? ` · port ${selected.lastPort}` : ""}`
                    : displayEndpoint(selected.endpoint)}
                </div>
              </div>
              <div className="detail__actions">
                <button
                  className="btn btn--primary"
                  disabled={busy === `connect:${selected.id}`}
                  title={
                    isRunning
                      ? "Focus the window this connection already has open"
                      : `Start or reach ${selected.name} and open its window`
                  }
                  onClick={() =>
                    void act(`connect:${selected.id}`, () => api.connect(selected.id), {
                      success: `${selected.name} connected`,
                    })
                  }
                >
                  <IconPlay /> {isRunning ? "Open window" : "Connect"}
                </button>
                <button
                  className="btn"
                  disabled={busy === `window:${selected.id}`}
                  onClick={() =>
                    void act(`window:${selected.id}`, () => api.openWindow(selected.id), {
                      success: "Window opened",
                    })
                  }
                >
                  New window
                </button>
                <button
                  className="btn"
                  disabled={busy === `test:${selected.id}`}
                  onClick={() =>
                    void act(
                      `test:${selected.id}`,
                      async () => {
                        const health = await api.testConnection(selected.id);
                        notify(
                          health.state === "connected" ? "ok" : "info",
                          health.detail ?? HEALTH_HINT[health.state],
                        );
                        return health;
                      },
                      { reload: "full" },
                    )
                  }
                >
                  <IconRefresh /> Test
                </button>
                {isRunning ? (
                  <button
                    className="btn btn--danger"
                    disabled={busy === `stop:${selected.id}`}
                    onClick={() =>
                      void act(
                        `stop:${selected.id}`,
                        async () => {
                          const stopped = await api.stopManaged(selected.id);
                          if (!stopped) notify("info", "That process was not started by this app.");
                          return stopped;
                        },
                        { reload: "full" },
                      )
                    }
                  >
                    <IconStop /> Stop
                  </button>
                ) : null}
              </div>
            </div>

            <div className="section">
              <div className="section__title">Health</div>
              <div className="kv">
                <div className="kv__k">State</div>
                <div className="kv__v">
                  <StatusDot health={selected.health} /> {selected.health.state}
                </div>
                <div className="kv__k">Detail</div>
                <div className="kv__v">
                  {selected.health.detail ?? HEALTH_HINT[selected.health.state]}
                </div>
                <div className="kv__k">Last connected</div>
                <div className="kv__v mono">{formatAgo(selected.lastConnectedAt, Date.now())}</div>
              </div>
            </div>

            <div className="section">
              <div className="section__title">Connection</div>
              <div className="kv">
                <div className="kv__k">Type</div>
                <div className="kv__v">{KIND_LABEL[selected.kind]}</div>
                <div className="kv__k">Ownership</div>
                <div className="kv__v">
                  {selected.kind === "localManaged"
                    ? "Managed by this app — it may start and stop this process."
                    : "External — this app attaches read-only and never stops it."}
                </div>
                {selected.kind === "localManaged" ? (
                  <>
                    <div className="kv__k">Profile</div>
                    <div className="kv__v mono">{selected.profile ?? "—"}</div>
                    <div className="kv__k">When the last window closes</div>
                    <div className="kv__v">
                      {selected.closeBehavior === "stopProcess"
                        ? "Stop the process this app started"
                        : "Keep the process running"}
                    </div>
                  </>
                ) : (
                  <>
                    <div className="kv__k">Endpoint</div>
                    <div className="kv__v mono">{displayEndpoint(selected.endpoint)}</div>
                  </>
                )}
                <div className="kv__k">Opening again</div>
                <div className="kv__v">
                  {selected.windowBehavior === "newWindow"
                    ? "Open another window"
                    : "Focus the existing window"}
                </div>
                <div className="kv__k">Tags</div>
                <div className="kv__v">
                  {selected.tags.length ? selected.tags.join(" · ") : <span className="muted">none</span>}
                </div>
                <div className="kv__k">Id</div>
                <div className="kv__v mono muted">{selected.id}</div>
              </div>
              <div className="actions">
                <button className="btn" onClick={() => onEdit(selected)}>
                  Edit
                </button>
                <button
                  className="btn"
                  onClick={() =>
                    void act(`dupe:${selected.id}`, () => api.duplicateConnection(selected.id), {
                      success: "Connection duplicated",
                      reload: "full",
                    })
                  }
                >
                  <IconCopy /> Duplicate
                </button>
                <button
                  className="btn"
                  onClick={() =>
                    void act(`fav:${selected.id}`, () => api.toggleFavorite(selected.id), {
                      reload: "state",
                    })
                  }
                >
                  <IconStar filled={selected.favorite} /> {selected.favorite ? "Unpin" : "Pin"}
                </button>
                <button
                  className="btn"
                  onClick={() =>
                    void act(
                      `default:${selected.id}`,
                      () => api.setDefault(state.settings.defaultConnectionId === selected.id ? null : selected.id),
                      { reload: "state" },
                    )
                  }
                >
                  {state.settings.defaultConnectionId === selected.id ? "Clear default" : "Set default"}
                </button>
                {selected.kind === "localManaged" && selected.profile ? (
                  <button
                    className="btn"
                    onClick={() => void act(`reveal:${selected.id}`, () => api.revealProfile(selected.profile ?? ""))}
                  >
                    <IconFolder /> Profile folder
                  </button>
                ) : null}
                <button
                  className="btn btn--danger"
                  disabled={busy === `delete:${selected.id}`}
                  onClick={() => {
                    if (!window.confirm(`Delete “${selected.name}”? Its window is closed too.`)) return;
                    void act(`delete:${selected.id}`, () => api.deleteConnection(selected.id), {
                      success: "Connection deleted",
                      reload: "full",
                    });
                  }}
                >
                  <IconTrash /> Delete
                </button>
              </div>
            </div>

            <div className="section">
              <div className="section__title">
                <IconTerminal /> Process log
                <span className="muted"> tokens redacted</span>
              </div>
              {logs.length === 0 ? (
                <p className="muted">
                  {isRunning
                    ? "No output captured yet."
                    : "This connection has no process started by this app."}
                </p>
              ) : (
                <pre className="logs">{logs.join("\n")}</pre>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}

export function profilesForForm(profiles: ProfileSummary[]): ProfileSummary[] {
  return profiles.filter((profile) => profile.webCapable && !profile.reserved);
}
