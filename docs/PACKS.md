# Plugin packs

A pack is a **versioned, declarative list of DSH plugins** that NAVIG Harness can install into a *managed* DSH profile. The manifest is compiled into the application (`include_str!("../../packs/navig-default/pack.json")`), so what you see is what ships in the binary — no download, no remote manifest, no surprise content.

## Manifest format

```json
{
  "schemaVersion": 1,
  "id": "navig-default",
  "name": "NAVIG Default",
  "version": "0.1.0",
  "dshRange": ">=0.2.0-rc.2, <0.3.0-0",
  "profilePrefix": "navig-harness-",
  "description": "…",
  "notes": ["…"],
  "entries": [
    {
      "name": "dsh-mcp-panel",
      "version": "0.6.29",
      "source": "npm",
      "required": true,
      "license": "Apache-2.0",
      "redistributable": true,
      "description": "…",
      "homepage": "https://www.npmjs.com/package/dsh-mcp-panel"
    }
  ]
}
```

- `schemaVersion` — a manifest newer than the app supports is **refused**, never partially applied.
- `dshRange` — a `semver` range over the installed DSH version. Written comma-separated (`">=0.2.0-rc.2, <0.3.0-0"`) because the Rust `semver` crate rejects npm's space-separated syntax.
- `required` — installed by "Install required plugins"; the others are opt-in per row.
- `redistributable` — `false` means the entry may be installed from its own source but is not shipped in this repository.

## What happens on install

1. The profile must exist and start with `navig-harness-`; a foreign profile is refused with a warning.
2. `version` is normalised (a leading `^`, `~`, `=` or `v` and any range operator are stripped); `*`, `file:` and `link:` specs are refused — a pack entry is a published package at a pinned version.
3. The upstream CLI is invoked with typed arguments and no shell:

   ```
   node <dsh bin> plugin --profile <managed-profile> add -w <name>@<version>
   ```

   `-w` (`--workspace-root`) is required, not decorative: a DSH profile ships a `pnpm-workspace.yaml` declaring `packages: ['.']`, so the profile itself is a pnpm workspace root and pnpm refuses a root dependency change without it (`ERR_PNPM_ADDING_TO_ROOT`). Without the flag, every install failed; that was found by running a real install against a throwaway `DSH_HOME` and is recorded in `docs/VERIFICATION.md`.

   DSH's own peer-dependency checks, pnpm lockfile and risk prompts apply exactly as they do on the command line. This app never edits a profile file by hand.
4. Output is written to `$DSH_HOME/logs/navig-harness-plugin-<time>.log` and the last 8 KiB is returned to the UI. (A file, not a pipe, so a chatty package manager cannot deadlock the app.) The run is bounded at 240 s.
5. The profile's `package.json` is re-read and compared with what was requested; a mismatch between "the CLI said ok" and "the file says otherwise" is reported as a failure.

Removal uses `plugin --profile <p> remove -w <name>`. Rollback is the DSH profile's own lockfile plus the pre-install `package.json`; if an install fails halfway, re-run the install or remove the entry — the app does not silently mutate anything else.

## The default pack

Entries in `packs/navig-default/pack.json` (verified against the installed DSH 0.2.0-rc.2 at audit time):

| Entry | Version | Licence | Required |
|---|---|---|---|
| `dsh-mcp-panel` | 0.6.29 | Apache-2.0 | yes |
| `@nanmicoder/dsh-agent-teams` | 0.1.26 | MIT | yes |
| `dsh-ui-ux-pro-max` | 1.4.1 | MIT | no |
| `dsh-notify-me` | 1.14.2 | not audited | no |
| `dsh-ops` | 0.4.1 | not audited | no |
| `sage-mem` | 1.9.0 | not audited | no |

Deliberately **excluded**: `@local/navig-pack`, `@local/navig-atlas`, `@local/navig-mcp` (local `link:` packages with no LICENSE file), `dsh-project-command` (`UNLICENSED`), `dsh-profile-manager`/`dsh-profile-studio` (peer ranges exclude DSH 0.2.x). They may work locally, but they cannot be redistributed or promised as compatible.

## Prerelease compatibility trap

npm's prerelease rule means `^0.2.0-rc.2` and `>=0.2.0-rc.1 <0.3.0-0` **do not** match `0.2.1-rc.2`. The app therefore always reports compatibility against the *installed* DSH version, and the range above is written so that 0.2.0-rc.2 matches and 0.2.1-rc.2 does not. When DSH publishes a new prerelease, update `dshRange` in the manifest and re-test — do not widen blindly.

## Exporting

**Packs → Export manifest** writes `navig-default.pack.json` into the app data directory and opens the folder, so the exact manifest a build shipped with can be inspected or diffed.
