---
name: muorg-stale-sidecar
description: Load when working on the Muorg monorepo (server/, client/, web-client/) and the desktop/Tauri app shows server-connection errors like "Could not create the profile — check the server connection", or API routes 404 that exist in server source. The Tauri app bundles a sidecar muorg-server binary that goes stale; rebuild and refresh it.
---

# Muorg stale sidecar binary

The Tauri desktop app (`client/`) does not run `server/` directly — it spawns a
bundled sidecar binary at:

```
client/src-tauri/binaries/muorg-server-<target-triple>   # e.g. muorg-server-aarch64-apple-darwin
```

That binary is copied by `scripts/copy-sidecar.sh` (run via `pnpm build:sidecar`
in `client/`, also part of `beforeBuildCommand`) from `server/target/release/muorg-server`.
It goes stale whenever the server source gains routes (the app itself stays newer).

## Symptom

The dev/release app starts fine and the sidecar answers on its port (e.g. 7700,
`GET /api/stats` → 200), but endpoints that exist in current server source return
404 — e.g. `POST /api/profiles` — and the UI reports generic errors such as
"Could not create the profile — check the server connection". Diagnosis:
`client/src-tauri/target/debug/muorg-server` (or the running sidecar process)
reports an older version than the current server source.

## Fix

```bash
cd server && cargo build            # or --release to match copy-sidecar.sh
cp server/target/debug/muorg-server client/src-tauri/binaries/muorg-server-$(rustc -vV | grep '^host:' | cut -d' ' -f2)
# then restart the app (stop and re-run `pnpm tauri dev` in client/)
```

Verify against the running sidecar, e.g.:

```bash
curl -s http://127.0.0.1:7700/api/profiles -H "Authorization: Bearer dev-key"   # expect 200, not 404
```

Note: the app's sidecar uses `~/Library/Application Support/com.muorg.muorg/muorg-server.toml`
(api_key is `dev-key` there; the repo's own `server/muorg-server.toml` uses `test-key`
on port 7700/7701 — a repo-run dev server and the app sidecar can collide on 7700,
run the repo one on another port).
