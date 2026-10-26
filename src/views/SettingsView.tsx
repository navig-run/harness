import { useEffect, useState } from "react";
import { IconFolder, IconRefresh } from "../components/Icons";
import { Pill } from "../components/common";
import { api } from "../lib/api";
import type { Settings } from "../lib/types";
import type { Manager } from "../lib/useApp";
import { shortPath } from "../lib/ui";

type Diagnostics = Awaited<ReturnType<typeof api.appInfo>>;

/** Settings plus the diagnostics an operator needs when something refuses to start. */
export function SettingsView({ manager }: { manager: Manager }) {
  const { state, report, busy, act, notify, refresh } = manager;
  const [draft, setDraft] = useState<Settings | null>(state?.settings ?? null);
  const [info, setInfo] = useState<Diagnostics | null>(null);
  const [hotkey, setHotkey] = useState(state?.settings.globalHotkey ?? "");

  useEffect(() => {
    if (state && !draft) setDraft(state.settings);
  }, [state, draft]);

  useEffect(() => {
    void api.appInfo().then(setInfo).catch(() => undefined);
  }, []);

  if (!state || !draft) return null;

  const patch = (next: Partial<Settings>) => setDraft({ ...draft, ...next });
  const dirty = JSON.stringify(draft) !== JSON.stringify(state.settings);

  return (
    <div className="content">
      <div className="section">
        <div className="section__title">Windows and lifecycle</div>
        <div className="field">
          <label className="check">
            <input
              type="checkbox"
              checked={draft.restoreWindows}
              onChange={(event) => patch({ restoreWindows: event.target.checked })}
            />
            Reopen the windows that were open when the app last closed
          </label>
          <label className="check">
            <input
              type="checkbox"
              checked={draft.runInTray}
              onChange={(event) => patch({ runInTray: event.target.checked })}
            />
            Keep running in the notification area when the manager is closed
          </label>
          <label className="check">
            <input
              type="checkbox"
              checked={draft.stopOwnedOnExit}
              onChange={(event) => patch({ stopOwnedOnExit: event.target.checked })}
            />
            Stop processes this app started when it exits
          </label>
          <label className="check">
            <input
              type="checkbox"
              checked={draft.stablePorts}
              onChange={(event) => patch({ stablePorts: event.target.checked })}
            />
            Reuse a connection&apos;s previous port when it is still free
          </label>
        </div>
      </div>

      <div className="section">
        <div className="section__title">Timing and keys</div>
        <div className="field__row">
          <div className="field">
            <label className="field__label" htmlFor="launch-timeout">
              Launch readiness timeout (seconds)
            </label>
            <input
              id="launch-timeout"
              className="input input--mono"
              value={Math.round(draft.launchTimeoutMs / 1000)}
              onChange={(event) => patch({ launchTimeoutMs: Number(event.target.value || 0) * 1000 })}
            />
            <span className="field__hint">
              How long a managed launch may take to print its ready line. 5–180 s.
            </span>
          </div>
          <div className="field">
            <label className="field__label" htmlFor="probe-timeout">
              Probe timeout (milliseconds)
            </label>
            <input
              id="probe-timeout"
              className="input input--mono"
              value={draft.probeTimeoutMs}
              onChange={(event) => patch({ probeTimeoutMs: Number(event.target.value || 0) })}
            />
            <span className="field__hint">Whole request budget for Test. 500–15000 ms.</span>
          </div>
        </div>
        <div className="field__row">
          <div className="field">
            <label className="field__label" htmlFor="hotkey">
              Global shortcut to show the manager
            </label>
            <input
              id="hotkey"
              className="input input--mono"
              value={hotkey}
              placeholder="Control+Alt+Space"
              onChange={(event) => setHotkey(event.target.value)}
              onBlur={() => patch({ globalHotkey: hotkey.trim() ? hotkey.trim() : null })}
            />
            <span className="field__hint">
              Empty disables it. Combos the OS already owns are reported on the next start.
            </span>
          </div>
          <div className="field">
            <label className="field__label" htmlFor="default-connection">
              Default connection
            </label>
            <select
              id="default-connection"
              className="select"
              value={draft.defaultConnectionId ?? ""}
              onChange={(event) => patch({ defaultConnectionId: event.target.value || null })}
            >
              <option value="">None</option>
              {state.connections.map((connection) => (
                <option key={connection.id} value={connection.id}>
                  {connection.name}
                </option>
              ))}
            </select>
          </div>
        </div>
        <div className="actions">
          <button
            className="btn btn--primary"
            disabled={!dirty || busy === "settings"}
            onClick={() =>
              void act("settings", () => api.updateSettings(draft), {
                success: "Settings saved",
                reload: "state",
              })
            }
          >
            Save settings
          </button>
          <button className="btn" disabled={!dirty} onClick={() => setDraft(state.settings)}>
            Revert
          </button>
        </div>
      </div>

      <div className="section">
        <div className="section__title">
          Diagnostics
          <button className="btn btn--icon" onClick={() => void refresh()} aria-label="Refresh diagnostics">
            <IconRefresh />
          </button>
        </div>
        {info ? (
          <div className="kv">
            <div className="kv__k">App</div>
            <div className="kv__v mono">NAVIG Harness {info.appVersion}</div>
            <div className="kv__k">Data directory</div>
            <div className="kv__v mono">{info.dataDir}</div>
            <div className="kv__k">DSH home</div>
            <div className="kv__v mono">{info.dshHome}</div>
            <div className="kv__k">Profiles</div>
            <div className="kv__v mono">{shortPath(info.profilesRoot, 4)}</div>
            <div className="kv__k">DSH runtime</div>
            <div className="kv__v mono">
              {info.dsh ? `${info.dsh.version ?? "unknown"} · ${shortPath(info.dsh.bin, 3)}` : info.dshError ?? "not found"}
            </div>
            <div className="kv__k">Supervised</div>
            <div className="kv__v mono">
              {info.supervised.length ? info.supervised.join(", ") : "none"}
            </div>
          </div>
        ) : (
          <p className="muted">Reading diagnostics…</p>
        )}
        <div className="actions">
          <button className="btn" onClick={() => void act("openData", () => api.openDataDir())}>
            <IconFolder /> Open data directory
          </button>
          <button
            className="btn"
            onClick={() => {
              if (!info) return;
              void navigator.clipboard.writeText(
                [
                  `NAVIG Harness ${info.appVersion}`,
                  `data: ${info.dataDir}`,
                  `dsh home: ${info.dshHome}`,
                  `dsh: ${info.dsh ? info.dsh.bin : info.dshError}`,
                ].join("\n"),
              );
              notify("ok", "Diagnostics copied. No tokens are included.");
            }}
          >
            Copy diagnostics
          </button>
        </div>
        {report?.warnings.length ? (
          <div className="banner" data-tone="warn">
            <div>
              <strong>Startup warnings</strong>
              <ul className="pack-notes">
                {report.warnings.map((warning) => (
                  <li key={warning}>{warning}</li>
                ))}
              </ul>
            </div>
          </div>
        ) : (
          <p className="muted">
            <Pill tone="ok">clean</Pill> No startup warnings were recorded.
          </p>
        )}
      </div>
    </div>
  );
}
