import { useEffect, useState } from "react";
import { IconCopy, IconClose, IconRefresh, IconTerminal, IconWindows } from "../components/Icons";
import { Empty, Pill } from "../components/common";
import { api } from "../lib/api";
import type { RunningInfo, WindowRecord } from "../lib/types";
import type { Manager } from "../lib/useApp";
import { formatAgo } from "../lib/ui";

/**
 * Every open window is its own record; a connection may own several. Closing one never touches the
 * others, and closing a remote window never stops the remote server.
 */
export function WindowsView({ manager }: { manager: Manager }) {
  const { state, report, busy, act, notify, refreshState } = manager;
  const [windows, setWindows] = useState<WindowRecord[]>([]);
  const [running, setRunning] = useState<RunningInfo[]>([]);

  useEffect(() => {
    let live = true;
    void Promise.all([api.listWindows(), api.bootstrap()])
      .then(([open, boot]) => {
        if (!live) return;
        setWindows(open);
        setRunning(boot.running);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [state?.windows.length, state?.connections.length, report?.running.length]);

  const nameOf = (id: string) =>
    state?.connections.find((connection) => connection.id === id)?.name ?? "unknown connection";

  const reload = async () => {
    const open = await api.listWindows();
    setWindows(open);
    await refreshState();
  };

  return (
    <div className="content">
      <div className="section">
        <div className="section__title">
          Open windows
          <span className="muted">{windows.length}</span>
          <button className="btn btn--icon" onClick={() => void reload()} aria-label="Refresh">
            <IconRefresh />
          </button>
        </div>
        {windows.length === 0 ? (
          <Empty
            icon={<IconWindows />}
            title="No DSH windows are open"
            hint="Connect a connection and open a window; each one keeps its own WebView2 data directory, so sessions never leak between connections."
          />
        ) : (
          <table className="table">
            <thead>
              <tr>
                <th>Window</th>
                <th>Connection</th>
                <th>Size</th>
                <th>Opened</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {windows.map((window) => (
                <tr key={window.id}>
                  <td className="mono">{window.label}</td>
                  <td>{nameOf(window.connectionId)}</td>
                  <td className="mono muted">
                    {window.width ?? "?"}×{window.height ?? "?"}
                  </td>
                  <td className="muted">{formatAgo(window.openedAt, Date.now())}</td>
                  <td className="table__actions">
                    <button
                      className="btn"
                      onClick={() => void act(`focus:${window.id}`, () => api.focusWindow(window.id), { reload: "state" })}
                    >
                      Focus
                    </button>
                    <button
                      className="btn btn--ghost"
                      title="Reload this window"
                      onClick={() => void act(`reload:${window.id}`, () => api.reloadWindow(window.id), { reload: "state" })}
                    >
                      <IconRefresh />
                    </button>
                    <button
                      className="btn btn--ghost"
                      title="Close this window only"
                      onClick={() =>
                        void act(
                          `close:${window.id}`,
                          async () => {
                            await api.closeWindow(window.id);
                            await reload();
                          },
                          { reload: "state" },
                        )
                      }
                    >
                      <IconClose />
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <div className="section">
        <div className="section__title">
          Processes this app started
          <span className="muted">{running.length}</span>
        </div>
        {running.length === 0 ? (
          <p className="muted">
            Nothing is supervised right now. Attached and remote instances never appear here, because
            this app does not own them.
          </p>
        ) : (
          <table className="table">
            <thead>
              <tr>
                <th>Connection</th>
                <th>PID</th>
                <th>Port</th>
                <th>Started</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {running.map((info) => (
                <tr key={info.connectionId}>
                  <td>{nameOf(info.connectionId)}</td>
                  <td className="mono">{info.pid}</td>
                  <td className="mono">{info.port}</td>
                  <td className="muted">{formatAgo(info.startedAt, Date.now())}</td>
                  <td className="table__actions">
                    <button
                      className="btn btn--ghost"
                      title="Copy the local URL (no token)"
                      onClick={() => {
                        void navigator.clipboard.writeText(info.url);
                        notify("ok", "Plain URL copied.");
                      }}
                    >
                      <IconCopy />
                    </button>
                    <button
                      className="btn btn--ghost"
                      title="Open a log window for this process"
                      onClick={() =>
                        void act(`logs:${info.connectionId}`, async () => {
                          const lines = await api.connectionLogs(info.connectionId);
                          notify("info", lines.slice(-3).join(" · ") || "No output captured yet.");
                          return lines;
                        })
                      }
                    >
                      <IconTerminal />
                    </button>
                    <button
                      className="btn btn--danger"
                      disabled={busy === `stop:${info.connectionId}`}
                      onClick={() =>
                        void act(
                          `stop:${info.connectionId}`,
                          async () => {
                            const stopped = await api.stopManaged(info.connectionId);
                            if (!stopped) notify("info", "That process was not started by this app.");
                            const open = await api.listWindows();
                            setWindows(open);
                            const boot = await api.bootstrap();
                            setRunning(boot.running);
                            return stopped;
                          },
                          { reload: "full" },
                        )
                      }
                    >
                      Stop
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p className="muted">
          <Pill tone="warn">note</Pill> Stopping asks DSH to exit; if the tree does not end, the app
          terminates only the process tree it created.
        </p>
      </div>
    </div>
  );
}
