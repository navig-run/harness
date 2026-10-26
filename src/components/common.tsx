import type { ReactNode } from "react";
import { IconClose } from "./Icons";
import type { HealthState, HealthStatus } from "../lib/types";
import { HEALTH_LABEL, HEALTH_TONE } from "../lib/ui";

export function StatusDot({ health }: { health: HealthStatus }) {
  const tone = HEALTH_TONE[health.state] ?? "idle";
  return (
    <span
      className={`dot dot--${tone}`}
      title={`${HEALTH_LABEL[health.state]}${health.detail ? ` — ${health.detail}` : ""}`}
      aria-label={HEALTH_LABEL[health.state]}
    />
  );
}

export function Pill({
  tone = "idle",
  children,
}: {
  tone?: "ok" | "warn" | "bad" | "accent" | "idle";
  children: ReactNode;
}) {
  return <span className={`pill${tone === "idle" ? "" : ` pill--${tone}`}`}>{children}</span>;
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="kbd">{children}</kbd>;
}

export function Empty({
  icon,
  title,
  hint,
  children,
}: {
  icon?: ReactNode;
  title: string;
  hint?: string;
  children?: ReactNode;
}) {
  return (
    <div className="empty">
      {icon ? <div className="empty__icon">{icon}</div> : null}
      <div className="empty__title">{title}</div>
      {hint ? <p className="empty__hint">{hint}</p> : null}
      {children}
    </div>
  );
}

export function Banner({
  tone = "bad",
  children,
  onDismiss,
}: {
  tone?: "bad" | "warn";
  children: ReactNode;
  onDismiss?: () => void;
}) {
  return (
    <div className="banner" data-tone={tone} role="status">
      <div>{children}</div>
      {onDismiss ? (
        <button className="banner__dismiss" onClick={onDismiss} aria-label="Dismiss">
          <IconClose size={14} />
        </button>
      ) : null}
    </div>
  );
}

/** Human sentences for the states an operator actually has to act on. */
export const HEALTH_HINT: Record<HealthState, string> = {
  unknown: "Not tested yet. Run Test to check reachability and authentication.",
  connected: "An authenticated DSH page answered. Windows can open.",
  authRequired:
    "The server answered but this app has no session for it. Start it from here, or use a launch link that carries a token.",
  incompatible: "Something answered, but it is not a DSH web UI on this origin.",
  blocked: "The host or origin was refused by the server's trust fence.",
  tlsError: "The TLS certificate could not be verified. This app never bypasses it.",
  offline: "Nothing is listening. Start the instance, then test again.",
  timeout: "Connected, but no answer in time. The server may be busy or behind a proxy.",
  stopped: "The managed process is not running.",
};
