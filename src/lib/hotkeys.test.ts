import { describe, expect, it } from "vitest";
import { routeShortcut } from "./hotkeys";
import type { Connection } from "./types";

const connection = (id: string, favorite = false): Connection => ({
  id,
  name: id,
  kind: "localExisting",
  endpoint: "http://127.0.0.1:3080/",
  profile: null,
  preferredPort: null,
  windowBehavior: "focusExisting",
  closeBehavior: "keepRunning",
  autoConnect: false,
  favorite,
  tags: [],
  health: { state: "unknown" },
  createdAt: 0,
  updatedAt: 0,
});

const list = [connection("alpha", true), connection("beta"), connection("gamma", true)];

describe("routeShortcut", () => {
  it("opens the switcher on Ctrl+K and on Cmd+K", () => {
    expect(routeShortcut({ key: "k", ctrlKey: true }, list, null)).toEqual({ type: "switcher" });
    expect(routeShortcut({ key: "K", metaKey: true }, list, null)).toEqual({ type: "switcher" });
  });

  it("ignores plain keys so typing in a field is never hijacked", () => {
    expect(routeShortcut({ key: "k" }, list, null)).toEqual({ type: "none" });
    expect(routeShortcut({ key: "1" }, list, null)).toEqual({ type: "none" });
  });

  it("opens a new window for the current connection on Ctrl+Shift+N", () => {
    expect(routeShortcut({ key: "n", ctrlKey: true, shiftKey: true }, list, list[1])).toEqual({
      type: "newWindow",
      connection: list[1],
    });
  });

  it("routes Ctrl+W and Ctrl+R to the manager only", () => {
    expect(routeShortcut({ key: "w", ctrlKey: true }, list, list[0])).toEqual({ type: "hideManager" });
    expect(routeShortcut({ key: "r", ctrlKey: true }, list, list[0])).toEqual({ type: "reloadManager" });
  });

  it("maps Ctrl+1..9 onto favourites first, then the full list", () => {
    expect(routeShortcut({ key: "1", ctrlKey: true }, list, null)).toEqual({
      type: "focusWindow",
      connection: list[0],
    });
    expect(routeShortcut({ key: "2", ctrlKey: true }, list, null)).toEqual({
      type: "focusWindow",
      connection: list[2],
    });
    expect(routeShortcut({ key: "3", ctrlKey: true }, list, null)).toEqual({
      type: "focusWindow",
      connection: null,
    });
    expect(routeShortcut({ key: "2", ctrlKey: true }, list, null)).not.toEqual({ type: "focusWindow", connection: list[1] });
  });

  it("does not steal Alt combinations", () => {
    expect(routeShortcut({ key: "1", ctrlKey: true, altKey: true }, list, null)).toEqual({ type: "none" });
  });
});
