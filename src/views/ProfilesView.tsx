import { useState } from "react";
import { IconFolder, IconPlay, IconPlus, IconRefresh } from "../components/Icons";
import { Empty, Pill } from "../components/common";
import { Dialog } from "../components/Dialog";
import { api } from "../lib/api";
import type { Connection, ProfileSummary } from "../lib/types";
import type { Manager } from "../lib/useApp";
import { shortPath } from "../lib/ui";

/**
 * Profiles are read from the real DSH home. Only web-capable profiles can be launched, and the
 * managed profile created here is written with the documented bundle contract, never by copying a
 * template blindly over an existing directory.
 */
export function ProfilesView({ manager }: { manager: Manager }) {
  const { report, state, busy, act, notify, refresh } = manager;
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [discovered, setDiscovered] = useState<{ port: number; url: string; state: string }[] | null>(null);

  if (!report) return null;
  const profiles = report.profiles;
  const managedProfiles = profiles.filter((profile) => profile.managed);
  const running = new Set((report.running ?? []).map((item) => item.connectionId));

  const connectionFor = (profile: ProfileSummary): Connection | undefined =>
    state?.connections.find(
      (connection) => connection.kind === "localManaged" && connection.profile === profile.name,
    );

  const startProfile = async (profile: ProfileSummary) => {
    const existing = connectionFor(profile);
    let id = existing?.id;
    if (!id) {
      const created = await api.saveConnection({
        id: null,
        name: profile.name,
        kind: "localManaged",
        endpoint: "",
        profile: profile.name,
        preferredPort: null,
        windowBehavior: "focusExisting",
        closeBehavior: "keepRunning",
        autoConnect: false,
        favorite: false,
        tags: [profile.managed ? "managed" : "profile"],
      });
      id = created.id;
      notify("ok", `Created connection “${created.name}” for this profile.`);
    }
    await api.connect(id);
    notify("ok", `Started ${profile.name}.`);
    await refresh();
  };

  const attach = async (url: string) => {
    await api.saveConnection({
      id: null,
      name: `Attached ${new URL(url).port || "80"}`,
      kind: "localExisting",
      endpoint: url,
      profile: null,
      preferredPort: null,
      windowBehavior: "focusExisting",
      closeBehavior: "keepRunning",
      autoConnect: false,
      favorite: false,
      tags: ["attached"],
    });
    notify("ok", "Attached connection added to the Connections view.");
    await refresh();
  };

  return (
    <div className="content">
      <div className="section">
        <div className="section__title">
          DSH install
          <button className="btn btn--icon" onClick={() => void refresh()} aria-label="Re-discover">
            <IconRefresh />
          </button>
        </div>
        {report.dsh ? (
          <>
            <div className="kv">
              <div className="kv__k">Version</div>
              <div className="kv__v mono">{report.dsh.version ?? "unknown"}</div>
              <div className="kv__k">CLI</div>
              <div className="kv__v mono">{shortPath(report.dsh.bin, 4)}</div>
              <div className="kv__k">DSH home</div>
              <div className="kv__v mono">{shortPath(report.dsh.home, 4)}</div>
            </div>
            <p className="note">
              Every profile below is started with <em>this</em> CLI. If you also run DSH Desktop and it ships a
              newer engine, that engine writes session logs this version cannot read — a window will then show
              <span className="mono"> “written by a newer harness”</span>. Point
              <span className="mono"> NAVIG_HARNESS_DSH_BIN </span> at a matching <span className="mono">
              @deepseek-ai/dsh/lib/bin.js</span>, or give the manager its own <span className="mono">DSH_HOME</span>,
              if the two must coexist.
            </p>
          </>
        ) : (
          <div className="banner" data-tone="bad">
            <div>
              No DeepSeek Harness CLI was found{report.dshError ? `: ${report.dshError}` : "."} Set
              <span className="mono"> NAVIG_HARNESS_DSH_BIN </span> to the path of
              <span className="mono"> @deepseek-ai/dsh/lib/bin.js </span>, then refresh.
            </div>
          </div>
        )}
      </div>

      <div className="section">
        <div className="section__title">
          Profiles
          <span className="muted">{profiles.length} discovered</span>
          <button className="btn" onClick={() => setCreating(true)}>
            <IconPlus /> Managed profile
          </button>
        </div>
        {profiles.length === 0 ? (
          <Empty title="No profiles found" hint={`Looked in ${shortPath(report.dshHome, 3)}.`} />
        ) : (
          <table className="table">
            <thead>
              <tr>
                <th>Profile</th>
                <th>Capability</th>
                <th>Bundles</th>
                <th>State</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {profiles.map((profile) => {
                const connection = connectionFor(profile);
                const isRunning = connection ? running.has(connection.id) : false;
                // A disabled button swallows pointer events, so the reason lives on a
                // wrapping span: hover must explain the row the operator cannot use.
                const startReason = profile.reserved
                  ? "Managed by the DSH Desktop app — start it there, not here"
                  : !profile.webCapable
                    ? "This profile's bundles contain no web app, so there is nothing to open in a window"
                    : isRunning
                      ? "Focus the window this profile is already serving"
                      : `Start ${profile.name} with ${report.dsh?.version ?? "the installed DSH"} and open its window`;
                return (
                  <tr key={profile.name}>
                    <td>
                      <span className="mono">{profile.name}</span>
                      <div className="muted mono">{shortPath(profile.path, 3)}</div>
                    </td>
                    <td>
                      {profile.webCapable ? (
                        <Pill tone="ok">web</Pill>
                      ) : (
                        <Pill tone="warn">no web UI</Pill>
                      )}
                      {profile.managed ? <Pill tone="accent">managed</Pill> : null}
                      {profile.reserved ? <Pill tone="bad">Electron</Pill> : null}
                    </td>
                    <td className="num mono">{profile.bundles.length}</td>
                    <td>
                      {isRunning ? (
                        <Pill tone="ok">running</Pill>
                      ) : profile.problem ? (
                        <span className="muted">{profile.problem}</span>
                      ) : (
                        <span className="muted">idle</span>
                      )}
                    </td>
                    <td className="table__actions">
                      <span className="tip" title={startReason}>
                        <button
                          className="btn"
                          disabled={!profile.webCapable || profile.reserved || busy === `start:${profile.name}`}
                          onClick={() =>
                            void act(`start:${profile.name}`, () => startProfile(profile), {
                              reload: "full",
                            })
                          }
                        >
                          <IconPlay /> {isRunning ? "Open window" : "Start"}
                        </button>
                      </span>
                      <button
                        className="btn btn--ghost"
                        onClick={() => void act(`reveal:${profile.name}`, () => api.revealProfile(profile.name))}
                        title="Open the profile folder"
                      >
                        <IconFolder />
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
        <p className="muted">
          Starting a profile creates one managed connection the first time and reuses it afterwards.
          External instances are never stopped by this app. Rows marked
          <span className="mono"> no web UI </span> have no browser surface in their bundles, and rows marked
          <span className="mono"> Electron </span> belong to DSH Desktop — neither can be started from here.
        </p>
      </div>

      <div className="section">
        <div className="section__title">
          Listening on this machine
          <button
            className="btn"
            onClick={() =>
              void act(
                "discover",
                async () => {
                  const found = await api.discoverInstances();
                  setDiscovered(found);
                  notify(
                    found.length ? "ok" : "info",
                    found.length ? `${found.length} DSH instance(s) answered.` : "Nothing answered on the usual ports.",
                  );
                  return found;
                },
              )
            }
            disabled={busy === "discover"}
          >
            <IconRefresh /> Scan
          </button>
        </div>
        {discovered === null ? (
          <p className="muted">
            Scan the loopback ports DSH usually binds, then attach to one without starting anything.
          </p>
        ) : discovered.length === 0 ? (
          <p className="muted">No DSH web server answered. Start one, or attach by address.</p>
        ) : (
          <table className="table">
            <thead>
              <tr>
                <th>Port</th>
                <th>State</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {discovered.map((instance) => (
                <tr key={instance.port}>
                  <td className="mono">{instance.port}</td>
                  <td className="mono">{instance.state}</td>
                  <td className="table__actions">
                    <button
                      className="btn"
                      onClick={() => void act(`attach:${instance.port}`, () => attach(instance.url), { reload: "full" })}
                    >
                      Attach
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {managedProfiles.length === 0 && report.dsh ? (
        <p className="muted">
          No managed profile yet. One keeps NAVIG plugins separate from your own DSH profiles.
        </p>
      ) : null}

      {creating ? (
        <Dialog
          title="New managed profile"
          subtitle="Writes the documented bundle contract. An existing profile is never overwritten."
          onClose={() => setCreating(false)}
          footer={
            <>
              <button className="btn" onClick={() => setCreating(false)}>
                Cancel
              </button>
              <button
                className="btn btn--primary"
                disabled={!newName.trim() || busy === "createProfile"}
                onClick={() =>
                  void act(
                    "createProfile",
                    async () => {
                      const profile = await api.createProfile(newName.trim());
                      notify("ok", `Profile ${profile.name} created and verified.`);
                      setCreating(false);
                      setNewName("");
                      return profile;
                    },
                    { reload: "full" },
                  )
                }
              >
                Create profile
              </button>
            </>
          }
        >
          <div className="field">
            <label className="field__label" htmlFor="profile-name">
              Name
            </label>
            <input
              id="profile-name"
              className="input"
              value={newName}
              placeholder="navig-lab"
              onChange={(event) => setNewName(event.target.value)}
            />
            <span className="field__hint">
              Stored as <span className="mono">navig-harness-&lt;name&gt;</span> so it can never collide
              with a profile you own. Bundles the base and web app, then verifies with
              <span className="mono"> --dump-default-config</span>.
            </span>
          </div>
        </Dialog>
      ) : null}
    </div>
  );
}
