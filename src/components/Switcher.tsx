import { useEffect, useMemo, useRef, useState } from "react";
import { IconSearch } from "./Icons";
import { Kbd } from "./common";
import type { Connection, ProfileSummary, WindowRecord } from "../lib/types";
import { buildSwitcherItems, type SwitcherItem } from "../lib/ui";

export interface SwitcherSources {
  connections: Connection[];
  profiles: ProfileSummary[];
  windows: WindowRecord[];
}

/**
 * Ctrl+K palette. Searches connections, profiles and open windows in one ranked list, and is fully
 * operable from the keyboard: type to filter, ↑/↓ to move, Enter to open, Esc to close.
 */
export function Switcher({
  sources,
  onPick,
  onClose,
}: {
  sources: SwitcherSources;
  onPick: (item: SwitcherItem) => void;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);

  const items = useMemo(
    () => buildSwitcherItems(query, sources.connections, sources.profiles, sources.windows).slice(0, 40),
    [query, sources],
  );

  useEffect(() => {
    input.current?.focus();
  }, []);

  useEffect(() => {
    setActive(0);
  }, [query]);

  useEffect(() => {
    const node = list.current?.querySelector<HTMLElement>(".switcher__item--active");
    node?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive((current) => Math.min(current + 1, Math.max(items.length - 1, 0)));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive((current) => Math.max(current - 1, 0));
    } else if (event.key === "Enter") {
      event.preventDefault();
      const item = items[active];
      if (item) onPick(item);
    } else if (event.key === "Escape") {
      event.preventDefault();
      onClose();
    }
  };

  const kindLabel = (item: SwitcherItem) =>
    item.kind === "connection" ? "Connection" : item.kind === "window" ? "Window" : "Profile";

  return (
    <div className="backdrop backdrop--top" onMouseDown={onClose}>
      <div
        className="switcher"
        role="dialog"
        aria-modal="true"
        aria-label="Quick switcher"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="switcher__input">
          <IconSearch />
          <input
            ref={input}
            value={query}
            placeholder="Search connections, profiles and windows…"
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={onKeyDown}
            aria-label="Search"
          />
          <Kbd>esc</Kbd>
        </div>
        <div className="switcher__list" ref={list}>
          {items.length === 0 ? (
            <div className="switcher__item">
              <div className="switcher__text">
                <div className="switcher__title">Nothing matches</div>
                <div className="switcher__sub">
                  Try a name, a port, or “managed” to see running profiles.
                </div>
              </div>
            </div>
          ) : (
            items.map((item, index) => (
              <button
                key={item.id}
                className={`switcher__item${index === active ? " switcher__item--active" : ""}`}
                onMouseEnter={() => setActive(index)}
                onClick={() => onPick(item)}
              >
                <span className="switcher__kind">{kindLabel(item)}</span>
                <span className="switcher__text">
                  <span className="switcher__title">
                    {item.favorite ? "★ " : ""}
                    {item.title}
                  </span>
                  <span className="switcher__sub">{item.subtitle}</span>
                </span>
                {item.meta ? <span className="mono muted">{item.meta}</span> : null}
              </button>
            ))
          )}
        </div>
        <div className="switcher__foot">
          <span>
            <Kbd>↑</Kbd> <Kbd>↓</Kbd> move
          </span>
          <span>
            <Kbd>↵</Kbd> open
          </span>
          <span>
            <Kbd>Ctrl</Kbd> <Kbd>Shift</Kbd> <Kbd>N</Kbd> new window
          </span>
        </div>
      </div>
    </div>
  );
}
