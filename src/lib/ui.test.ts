import { describe, expect, it } from "vitest";
import {
  buildSwitcherItems,
  displayEndpoint,
  formatAgo,
  fuzzyScore,
  validateConnectionDraft,
  validatePort,
} from "./ui";
import type { Connection, ProfileSummary, WindowRecord } from "./types";

const connection = (id: string, name: string, favorite = false): Connection => ({
  id,
  name,
  kind: "remoteDirect",
  endpoint: "https://dsh.example.com/?token=secret-token-value",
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

const profile = (name: string, managed = false): ProfileSummary => ({
  name,
  path: `C:/Users/x/.dsh/profiles/${name}`,
  webCapable: true,
  bundles: ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"],
  dependencies: 2,
  managed,
  reserved: false,
  patchBytes: 120,
  problem: null,
});

const windowRecord = (id: string): WindowRecord => ({
  id,
  label: `dsh-${id}`,
  connectionId: "c1",
  title: "dsh web",
  openedAt: 0,
});

describe("displayEndpoint", () => {
  it("never renders a launch token", () => {
    const text = displayEndpoint("http://127.0.0.1:52154/?token=abc123");
    expect(text).toBe("http://127.0.0.1:52154/");
    expect(text).not.toContain("abc123");
    expect(text).not.toContain("token");
  });

  it("strips userinfo and handles an unparseable value", () => {
    expect(displayEndpoint("https://user:pw@host.example.com/x")).toBe("https://host.example.com/x");
    expect(displayEndpoint("not a url/?token=x")).toBe("not a url/");
    expect(displayEndpoint(null)).toBe("—");
  });
});

describe("fuzzyScore", () => {
  it("ranks a subsequence match above no match, and disqualifies a non-match with -1", () => {
    expect(fuzzyScore("loc", "local web")).toBeGreaterThan(0);
    expect(fuzzyScore("zzz", "local web")).toBe(-1);
  });

  it("prefers a word-start match over a mid-word one", () => {
    expect(fuzzyScore("web", "local web")).toBeGreaterThan(fuzzyScore("eb", "local web"));
  });

  it("matches everything for an empty query", () => {
    expect(fuzzyScore("", "anything")).toBe(0);
  });
});

describe("buildSwitcherItems", () => {
  const sources: [Connection[], ProfileSummary[], WindowRecord[]] = [
    [connection("c1", "Local web", true), connection("c2", "Homelab")],
    [profile("web"), profile("navig-harness-demo", true)],
    [windowRecord("w1")],
  ];

  it("returns connections, profiles and windows for an empty query", () => {
    const items = buildSwitcherItems("", ...sources);
    expect(items.filter((item) => item.kind === "connection")).toHaveLength(2);
    expect(items.filter((item) => item.kind === "profile")).toHaveLength(2);
    expect(items.filter((item) => item.kind === "window")).toHaveLength(1);
  });

  it("puts favourites first and filters by query", () => {
    const items = buildSwitcherItems("local", ...sources);
    expect(items.length).toBeGreaterThan(0);
    expect(items[0].id).toBe("connection:c1");
    expect(items[0].favorite).toBe(true);
  });

  it("marks managed profiles in the metadata", () => {
    const items = buildSwitcherItems("demo", ...sources);
    const entry = items.find((item) => item.kind === "profile");
    expect(entry?.meta).toBe("managed");
  });

  it("finds a window by its label", () => {
    const items = buildSwitcherItems("dsh-w1", ...sources);
    expect(items.some((item) => item.kind === "window")).toBe(true);
  });
});

describe("validation", () => {
  it("requires a name and, for non-managed kinds, an endpoint", () => {
    expect(validateConnectionDraft({ name: " ", kind: "localExisting", endpoint: "x", profile: null })).toContain("name");
    expect(
      validateConnectionDraft({ name: "x", kind: "localExisting", endpoint: "  ", profile: null }),
    ).toContain("address");
    expect(validateConnectionDraft({ name: "x", kind: "remoteDirect", endpoint: "  ", profile: null })).toContain(
      "endpoint",
    );
    expect(validateConnectionDraft({ name: "x", kind: "localManaged", endpoint: "", profile: null })).toContain(
      "profile",
    );
    expect(validateConnectionDraft({ name: "x", kind: "localManaged", endpoint: "", profile: "web" })).toBeNull();
  });

  it("bounds the preferred port to the unprivileged range", () => {
    expect(validatePort("")).toBeNull();
    expect(validatePort("80")).toContain("1024");
    expect(validatePort("abc")).toContain("digits");
    expect(validatePort("18400")).toBeNull();
  });
});

describe("formatAgo", () => {
  it("never claims precision it does not have", () => {
    const now = 1_000_000_000;
    expect(formatAgo(now - 5_000, now)).toBe("just now");
    expect(formatAgo(now - 120_000, now)).toBe("2 min ago");
    expect(formatAgo(now - 3 * 3_600_000, now)).toBe("3 h ago");
    expect(formatAgo(null, now)).toBe("never");
  });
});
