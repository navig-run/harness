import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, IpcError, toIpcError } from "./api";
import type { AppState, BootstrapReport } from "./types";

export type ToastTone = "ok" | "error" | "info";

export interface Toast {
  id: number;
  tone: ToastTone;
  text: string;
}

let toastSeq = 0;

export interface Manager {
  report: BootstrapReport | null;
  state: AppState | null;
  loading: boolean;
  error: IpcError | null;
  busy: string | null;
  toasts: Toast[];
  notify: (tone: ToastTone, text: string) => void;
  dismiss: (id: number) => void;
  /** Full reload: DSH install, profiles, running instances, connections. */
  refresh: () => Promise<void>;
  /** Cheap reload: connections, windows and settings only. */
  refreshState: () => Promise<void>;
  /** Run one action with a busy flag, error toast and a state refresh on success. */
  act: <T>(
    key: string,
    run: () => Promise<T>,
    options?: { success?: string; reload?: "state" | "full" },
  ) => Promise<T | null>;
}

/**
 * One store for the whole manager window.
 *
 * Health is never polled on a timer: it changes only when the user tests, connects or detaches, so
 * the UI cannot drift into showing a stale "connected" badge it invented itself.
 */
export function useManager(): Manager {
  const [report, setReport] = useState<BootstrapReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<IpcError | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const notify = useCallback((tone: ToastTone, text: string) => {
    const id = ++toastSeq;
    setToasts((current) => [...current.slice(-3), { id, tone, text }]);
    const life = tone === "error" ? 9000 : 4500;
    window.setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, life);
  }, []);

  const dismiss = useCallback((id: number) => {
    setToasts((current) => current.filter((toast) => toast.id !== id));
  }, []);

  const refresh = useCallback(async () => {
    try {
      const next = await api.bootstrap();
      if (!mounted.current) return;
      setReport(next);
      setError(null);
    } catch (failure) {
      if (!mounted.current) return;
      setError(toIpcError(failure));
    } finally {
      if (mounted.current) setLoading(false);
    }
  }, []);

  const refreshState = useCallback(async () => {
    try {
      const state = await api.getState();
      if (!mounted.current) return;
      setReport((current) => (current ? { ...current, state } : current));
    } catch (failure) {
      if (!mounted.current) return;
      setError(toIpcError(failure));
    }
  }, []);

  const act = useCallback(
    async <T,>(
      key: string,
      run: () => Promise<T>,
      options?: { success?: string; reload?: "state" | "full" },
    ): Promise<T | null> => {
      setBusy(key);
      try {
        const result = await run();
        if (options?.success) notify("ok", options.success);
        if (options?.reload === "full") await refresh();
        else await refreshState();
        return result;
      } catch (failure) {
        const failureAsError = toIpcError(failure);
        notify("error", failureAsError.message);
        return null;
      } finally {
        if (mounted.current) setBusy(null);
      }
    },
    [notify, refresh, refreshState],
  );

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // The backend restores windows on its own thread, a moment after the manager loads. It emits this
  // event when that work is finished, so the first paint can be instant without leaving the list
  // showing a stale health badge or a process count from before the restore.
  useEffect(() => {
    let stop: (() => void) | null = null;
    let cancelled = false;
    void import("@tauri-apps/api/event")
      .then(({ listen }) => listen("state-changed", () => void refresh()))
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch(() => {
        // Running in a plain browser (design preview): there is no backend to notify us.
      });
    return () => {
      cancelled = true;
      if (stop) stop();
    };
  }, [refresh]);

  // Connections, windows and settings are cheap to re-read; do it when the window regains focus so a
  // window opened from the tray or the CLI shows up.
  useEffect(() => {
    const onFocus = () => {
      void refreshState();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refreshState]);

  const state = useMemo(() => report?.state ?? null, [report]);

  return {
    report,
    state,
    loading,
    error,
    busy,
    toasts,
    notify,
    dismiss,
    refresh,
    refreshState,
    act,
  };
}
