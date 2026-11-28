import { useMemo, useState } from "react";
import { Dialog } from "./Dialog";
import type {
  CloseBehavior,
  Connection,
  ConnectionInput,
  ConnectionKind,
  ProfileSummary,
  WindowBehavior,
} from "../lib/types";
import { KIND_HINT, KIND_LABEL, validateConnectionDraft, validatePort } from "../lib/ui";

const KINDS: ConnectionKind[] = ["localManaged", "localExisting", "remoteDirect", "remoteTunnel"];

export interface ConnectionFormProps {
  initial?: Connection | null;
  profiles: ProfileSummary[];
  defaultProfile?: string | null;
  busy: boolean;
  onClose: () => void;
  onSubmit: (input: ConnectionInput) => void;
}

/**
 * Add/edit dialog. The fields shown follow the connection kind, because a managed local instance
 * needs a profile while a remote endpoint needs a URL — showing both at once invites invalid records.
 */
export function ConnectionForm({
  initial,
  profiles,
  defaultProfile,
  busy,
  onClose,
  onSubmit,
}: ConnectionFormProps) {
  const [name, setName] = useState(initial?.name ?? "");
  const [kind, setKind] = useState<ConnectionKind>(initial?.kind ?? "localManaged");
  const [endpoint, setEndpoint] = useState(initial?.endpoint ?? "");
  const [profile, setProfile] = useState<string | null>(initial?.profile ?? defaultProfile ?? null);
  const [port, setPort] = useState(initial?.preferredPort ? String(initial.preferredPort) : "");
  const [windowBehavior, setWindowBehavior] = useState<WindowBehavior>(
    initial?.windowBehavior ?? "focusExisting",
  );
  const [closeBehavior, setCloseBehavior] = useState<CloseBehavior>(
    initial?.closeBehavior ?? "keepRunning",
  );
  const [autoConnect, setAutoConnect] = useState(initial?.autoConnect ?? false);
  const [favorite, setFavorite] = useState(initial?.favorite ?? false);
  const [tags, setTags] = useState((initial?.tags ?? []).join(", "));
  const [touched, setTouched] = useState(false);

  const launchable = useMemo(
    () => profiles.filter((item) => item.webCapable && !item.reserved),
    [profiles],
  );

  const draftProblem =
    validateConnectionDraft({ name, kind, endpoint, profile }) ??
    (kind === "localManaged" ? validatePort(port) : null);
  const endpointProblem = touched && kind !== "localManaged" && !endpoint.trim()
    ? "An endpoint is required for this connection type."
    : null;

  const submit = () => {
    setTouched(true);
    if (draftProblem) return;
    onSubmit({
      id: initial?.id ?? null,
      name: name.trim(),
      kind,
      endpoint: kind === "localManaged" ? "" : endpoint.trim(),
      profile: kind === "localManaged" ? profile : null,
      preferredPort: port.trim() ? Number(port.trim()) : null,
      windowBehavior,
      closeBehavior: kind === "localManaged" ? closeBehavior : "keepRunning",
      autoConnect,
      favorite,
      tags: tags
        .split(",")
        .map((tag) => tag.trim())
        .filter(Boolean)
        .slice(0, 8),
    });
  };

  return (
    <Dialog
      title={initial ? "Edit connection" : "Add connection"}
      subtitle="Endpoints are validated here and again in the backend. Tokens are never stored."
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button className="btn btn--primary" onClick={submit} disabled={busy || Boolean(draftProblem)}>
            {initial ? "Save changes" : "Add connection"}
          </button>
        </>
      }
    >
      <div className="field">
        <label className="field__label" htmlFor="cf-name">
          Name
        </label>
        <input
          id="cf-name"
          className="input"
          value={name}
          placeholder="Local web, Homelab, Client demo…"
          onChange={(event) => setName(event.target.value)}
        />
      </div>

      <div className="field">
        <span className="field__label">Connection type</span>
        <div className="grid2">
          {KINDS.map((option) => (
            <button
              key={option}
              className={`seg__btn${kind === option ? " seg__btn--active" : ""}`}
              onClick={() => setKind(option)}
              type="button"
            >
              <div className="seg__title">{KIND_LABEL[option]}</div>
              <div className="seg__hint">{KIND_HINT[option]}</div>
            </button>
          ))}
        </div>
      </div>

      {kind === "localManaged" ? (
        <div className="field__row">
          <div className="field">
            <label className="field__label" htmlFor="cf-profile">
              DSH profile
            </label>
            <select
              id="cf-profile"
              className="select"
              value={profile ?? ""}
              onChange={(event) => setProfile(event.target.value || null)}
            >
              <option value="">Choose a web-capable profile…</option>
              {launchable.map((item) => (
                <option key={item.name} value={item.name}>
                  {item.name}
                  {item.managed ? " (managed)" : ""}
                </option>
              ))}
            </select>
            <span className="field__hint">
              Only profiles that bundle the web app can be launched. The Electron-managed
              `desktop` profile is never started here.
            </span>
          </div>
          <div className="field">
            <label className="field__label" htmlFor="cf-port">
              Preferred port
            </label>
            <input
              id="cf-port"
              className="input input--mono"
              value={port}
              placeholder="automatic"
              onChange={(event) => setPort(event.target.value)}
            />
            <span className="field__hint">Empty picks a free port; the real one is always reported.</span>
          </div>
        </div>
      ) : (
        <div className="field">
          <label className="field__label" htmlFor="cf-endpoint">
            Endpoint
          </label>
          <input
            id="cf-endpoint"
            className={`input input--mono${endpointProblem ? " input--bad" : ""}`}
            value={endpoint}
            placeholder={kind === "localExisting" ? "127.0.0.1:3080" : "https://dsh.example.com"}
            onChange={(event) => setEndpoint(event.target.value)}
          />
          <span className="field__hint">
            {endpointProblem ??
              (kind === "localExisting"
                ? "Loopback HTTP. Attaches to a process this app did not start and will never stop."
                : "HTTPS is required for anything that is not loopback. A launch token in the link is used once and not saved.")}
          </span>
        </div>
      )}

      <div className="field__row">
        <div className="field">
          <span className="field__label">Opening again</span>
          <select
            className="select"
            value={windowBehavior}
            onChange={(event) => setWindowBehavior(event.target.value as WindowBehavior)}
          >
            <option value="focusExisting">Focus the existing window</option>
            <option value="newWindow">Open another window</option>
          </select>
        </div>
        {kind === "localManaged" ? (
          <div className="field">
            <span className="field__label">When its last window closes</span>
            <select
              className="select"
              value={closeBehavior}
              onChange={(event) => setCloseBehavior(event.target.value as CloseBehavior)}
            >
              <option value="keepRunning">Keep the DSH process running</option>
              <option value="stopProcess">Stop the process this app started</option>
            </select>
          </div>
        ) : (
          <div className="field">
            <span className="field__label">Ownership</span>
            <div className="field__hint mono">
              external — never stopped by this app
            </div>
          </div>
        )}
      </div>

      <div className="field">
        <label className="field__label" htmlFor="cf-tags">
          Tags
        </label>
        <input
          id="cf-tags"
          className="input"
          value={tags}
          placeholder="work, homelab"
          onChange={(event) => setTags(event.target.value)}
        />
      </div>

      <div className="field__row">
        <label className="check">
          <input
            type="checkbox"
            checked={autoConnect}
            onChange={(event) => setAutoConnect(event.target.checked)}
          />
          Start this profile when its window is restored
        </label>
        <label className="check">
          <input
            type="checkbox"
            checked={favorite}
            onChange={(event) => setFavorite(event.target.checked)}
          />
          Pin to favourites
        </label>
      </div>

      {draftProblem ? <div className="error">{draftProblem}</div> : null}
    </Dialog>
  );
}
