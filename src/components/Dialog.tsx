import { useEffect, useRef, type ReactNode } from "react";
import { IconClose } from "./Icons";

/**
 * Modal surface. Traps nothing but focus-restores its opener and closes on Escape, which is what a
 * keyboard-first manager needs; the backdrop is inert so a stray click cannot dismiss a form with
 * unsaved edits — only the buttons and Escape do.
 */
export function Dialog({
  title,
  subtitle,
  children,
  footer,
  onClose,
  width = 620,
}: {
  title: string;
  subtitle?: string;
  children: ReactNode;
  footer?: ReactNode;
  onClose: () => void;
  width?: number;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const opener = useRef<Element | null>(null);

  useEffect(() => {
    opener.current = document.activeElement;
    const first = panel.current?.querySelector<HTMLElement>(
      "input,select,textarea,button:not([data-skip-focus])",
    );
    first?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      if (opener.current instanceof HTMLElement) opener.current.focus();
    };
  }, [onClose]);

  return (
    <div className="backdrop backdrop--center">
      <div className="dialog" role="dialog" aria-modal="true" aria-label={title} ref={panel} style={{ width }}>
        <div className="dialog__head">
          <div>
            <div className="dialog__title">{title}</div>
            {subtitle ? <div className="muted">{subtitle}</div> : null}
          </div>
          <button className="btn btn--icon" onClick={onClose} aria-label="Close" data-skip-focus>
            <IconClose />
          </button>
        </div>
        <div className="dialog__body">{children}</div>
        {footer ? <div className="dialog__footer">{footer}</div> : null}
      </div>
    </div>
  );
}
