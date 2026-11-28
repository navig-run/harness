import { useEffect, useState } from "react";
import { IconBox, IconCheck, IconFolder, IconRefresh, IconTrash } from "../components/Icons";
import { Empty, Pill } from "../components/common";
import { api } from "../lib/api";
import type { PackOverview } from "../lib/types";
import type { Manager } from "../lib/useApp";

/**
 * The pack is a versioned manifest compiled into the binary. Installing delegates to the upstream
 * `dsh plugin` CLI and is restricted to profiles this app created, so a user's own profiles are
 * never touched.
 */
export function PacksView({
  manager,
  onOpenProfiles,
}: {
  manager: Manager;
  onOpenProfiles: () => void;
}) {
  const { report, busy, act, notify, refresh } = manager;
  const managed = (report?.profiles ?? []).filter((profile) => profile.managed);
  const [profile, setProfile] = useState<string | null>(managed[0]?.name ?? null);
  const [overview, setOverview] = useState<PackOverview | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const target = profile ?? managed[0]?.name ?? null;

  const load = async (name: string | null) => {
    if (!name) {
      setOverview(null);
      setLoadError(null);
      return;
    }
    try {
      const next = await api.packOverview(name);
      setOverview(next);
      setLoadError(null);
    } catch (failure) {
      setOverview(null);
      setLoadError(failure instanceof Error ? failure.message : String(failure));
    }
  };

  useEffect(() => {
    void load(target);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target, report?.dsh?.version]);

  if (!report) return null;

  return (
    <div className="content">
      <div className="section">
        <div className="section__title">
          NAVIG pack
          <span className="muted">{overview ? `v${overview.version}` : "not loaded"}</span>
          <button className="btn" onClick={() => void act("exportPack", () => api.exportPack())}>
            <IconFolder /> Export manifest
          </button>
        </div>

        {managed.length === 0 ? (
          <Empty
            icon={<IconBox />}
            title="No managed profile yet"
            hint="The pack installs only into a profile whose name starts with navig-harness-. Create one in Profiles, then come back."
          >
            <button className="btn btn--primary" onClick={onOpenProfiles}>
              Open Profiles
            </button>
          </Empty>
        ) : (
          <>
            <div className="field__row">
              <div className="field">
                <label className="field__label" htmlFor="pack-profile">
                  Managed profile
                </label>
                <select
                  id="pack-profile"
                  className="select"
                  value={target ?? ""}
                  onChange={(event) => setProfile(event.target.value)}
                >
                  {managed.map((item) => (
                    <option key={item.name} value={item.name}>
                      {item.name}
                    </option>
                  ))}
                </select>
              </div>
              <div className="field">
                <span className="field__label">Compatibility</span>
                <div className="field__hint mono">
                  {overview
                    ? overview.compatible
                      ? `compatible with dsh ${overview.dshVersion ?? "?"}`
                      : `requires dsh ${overview.dshRange}`
                    : "unknown"}
                </div>
              </div>
            </div>

            {loadError ? <div className="banner" data-tone="bad">{loadError}</div> : null}

            {overview ? (
              <>
                <div className="kv">
                  <div className="kv__k">Pack</div>
                  <div className="kv__v">
                    {overview.name} <span className="mono muted">{overview.id}</span>
                  </div>
                  <div className="kv__k">DSH range</div>
                  <div className="kv__v mono">{overview.dshRange}</div>
                  <div className="kv__k">Target</div>
                  <div className="kv__v mono">
                    {overview.profile} {overview.managedProfile ? "" : "(not managed — read only)"}
                  </div>
                </div>

                {overview.warnings.map((warning) => (
                  <div className="banner" data-tone="warn" key={warning}>
                    <div>{warning}</div>
                  </div>
                ))}

                <table className="table">
                  <thead>
                    <tr>
                      <th>Plugin</th>
                      <th>Version</th>
                      <th>License</th>
                      <th>State</th>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {overview.entries.map((entry) => (
                      <tr key={entry.name}>
                        <td>
                          <span className="mono">{entry.name}</span>
                          {entry.required ? <Pill tone="accent">required</Pill> : null}
                          <div className="muted">{entry.description}</div>
                        </td>
                        <td className="mono">{entry.installedVersion ?? entry.version}</td>
                        <td className="mono muted">{entry.license ?? "—"}</td>
                        <td>
                          {entry.state === "installed" ? (
                            <Pill tone="ok">installed</Pill>
                          ) : entry.state === "otherVersion" ? (
                            <Pill tone="warn">other version</Pill>
                          ) : (
                            <span className="muted">missing</span>
                          )}
                        </td>
                        <td className="table__actions">
                          {entry.state === "missing" ? (
                            <button
                              className="btn"
                              disabled={!overview.managedProfile || busy === `pack:${entry.name}`}
                              onClick={() =>
                                void act(
                                  `pack:${entry.name}`,
                                  async () => {
                                    const result = await api.installPackEntry(overview.profile, entry.name);
                                    if (!result.installed) notify("error", result.log.slice(-400));
                                    await load(overview.profile);
                                    return result;
                                  },
                                  { reload: "full" },
                                )
                              }
                              title={overview.managedProfile ? "Install with dsh plugin add" : "Managed profiles only"}
                            >
                              <IconCheck /> Install
                            </button>
                          ) : (
                            <button
                              className="btn btn--ghost"
                              disabled={!overview.managedProfile || busy === `pack-remove:${entry.name}`}
                              onClick={() =>
                                void act(`pack-remove:${entry.name}`, async () => {
                                  const result = await api.removePackEntry(overview.profile, entry.name);
                                  await load(overview.profile);
                                  return result;
                                })
                              }
                              title="Remove with dsh plugin remove"
                            >
                              <IconTrash />
                            </button>
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>

                <div className="actions">
                  <button
                    className="btn btn--primary"
                    disabled={!overview.managedProfile || busy === "applyPack"}
                    onClick={() =>
                      void act(
                        "applyPack",
                        async () => {
                          const results = await api.applyPack(overview.profile);
                          const failed = results.filter((item) => !item.installed);
                          notify(
                            failed.length ? "error" : "ok",
                            failed.length
                              ? `${failed.length} plugin(s) failed; open the pack log for details.`
                              : "All required plugins installed and verified.",
                          );
                          await load(overview.profile);
                          return results;
                        },
                        { reload: "full" },
                      )
                    }
                  >
                    Install required plugins
                  </button>
                  <button
                    className="btn"
                    onClick={() =>
                      void act("reloadPack", async () => {
                        await refresh();
                        await load(target);
                      })
                    }
                  >
                    <IconRefresh /> Re-check
                  </button>
                </div>

                <p className="muted">{overview.description}</p>
                <ul className="pack-notes">
                  {overview.notes.map((note) => (
                    <li key={note}>{note}</li>
                  ))}
                </ul>
              </>
            ) : null}
          </>
        )}
      </div>
    </div>
  );
}
