/**
 * Chromecast control for the desktop app.
 *
 * Split brain by necessity: discovery runs in the Tauri process (in-process
 * mDNS is what carries the macOS entitlements), while the session itself —
 * connect, stream, transport — is driven by the server sidecar over HTTP. The
 * HTTP half goes through the shared spec-typed client; the discovery half
 * through `invoke`.
 */

import { invoke } from "@tauri-apps/api/core";
import { api, getBackendMode, getLocalApiKey, streamUrl } from "./client";
import { createApi, createTransport } from "@shared/api";
import type { CatalogTrack } from "../types";
import type { CastSessionStatus, CastDevice } from "../stores/cast";

/**
 * Cast sessions must always be driven by the LOCAL sidecar: the Chromecast
 * lives on this machine's LAN, so a remote server (online mode) can never
 * reach it and the session would hang in "connecting". Only discovery is
 * Tauri-local mDNS; everything below goes to the sidecar regardless of the
 * configured backend mode.
 *
 * Note the explicit 127.0.0.1, not "localhost": the sidecar binds IPv4 only,
 * and a webview resolving localhost to ::1 would fail before reaching it.
 */
const LOCAL_CAST_URL = "http://127.0.0.1:7700";
const localApi = createApi(
  createTransport({
    baseUrl: () => LOCAL_CAST_URL,
    apiKey: () => getLocalApiKey(),
  }),
);

export interface CastStatusResponse {
  session: CastSessionStatus;
  /** Id of the current cast session, empty when idle. */
  session_id: string;
  volume: number;
}

// ── Discovery: Tauri commands ────────────────────────────────────────────────

export function getDevices(): Promise<CastDevice[]> {
  return invoke<CastDevice[]>("cast_get_devices");
}

export async function startDiscovery(): Promise<void> {
  await invoke<void>("cast_start_discovery");
}

export async function stopDiscovery(): Promise<void> {
  await invoke<void>("cast_stop_discovery");
}

// ── Session: the sidecar's /api/cast/* routes ────────────────────────────────

export function getStatus(): Promise<CastStatusResponse> {
  return localApi.castStatus() as Promise<CastStatusResponse>;
}

/**
 * Start casting. Resolves to the session id the server stamped the session
 * with; while polling {@link getStatus}, an active session whose `session_id`
 * differs from this one means another device took the session over.
 */
export async function castPlay(
  trackId: number,
  deviceAddress: string,
  devicePort: number,
  track?: Pick<CatalogTrack, "title" | "artist" | "album" | "duration_secs">,
): Promise<string> {
  // Online mode: hand the sidecar the remote server's own stream URL for this
  // track, so it can proxy it to the cast device over the LAN even when the
  // file is not on local disk. (When it is, the sidecar streams the local file.)
  let sourceUrl: string | undefined;
  if (getBackendMode() === "online") {
    const token = await api.getStreamToken(trackId);
    sourceUrl = streamUrl(trackId, token);
  }
  return localApi.castPlay(deviceAddress, devicePort, trackId, track, sourceUrl);
}

export function castPause(): Promise<void> {
  return localApi.castPause();
}

export function castResume(): Promise<void> {
  return localApi.castResume();
}

export function castStop(): Promise<void> {
  return localApi.castStop();
}

export function castSeek(
  positionSecs: number,
  wasPlaying: boolean,
): Promise<void> {
  return localApi.castSeek(positionSecs, wasPlaying);
}

export function setCastVolume(level: number): Promise<void> {
  return localApi.castSetVolume(level);
}
