# Plan: AI "sparkle" assistant in the search bar (Needle 3, on-device)

> Scope: **web client (`web-client/`) and desktop client (`client/`)** only.
> The Android client is deliberately untouched for now — on-device model
> support there (Whistle/Needle via the Cactus Android artifacts) will be
> investigated separately.

Goal: a sparkle icon on the right of the library search bar opens a small
overlay chat window with example prompts ("Play <song> by <artist>"); Needle 3
runs **on-device in the browser** (Cactus Compute, WebAssembly/WebGPU via their
JS SDK) and, when confident, emits a tool call that Muorg executes to start
playing the matched track.

No server changes needed for v1 — the model and inference live in the
web client, so nothing leaves the device.

## Gating (implemented)

Both features live behind **Settings → Labs**:

- Subsection **"Enable AI features"** — master switch (`muorg-web-labs-ai`).
  Turning it off also clears both model prefs.
- **Needle** (`muorg-web-labs-needle`) — enables the Robot Happy button on the
  right of the search bar (`robot-happy` icon in the shared Mage set) and the
  Needle model download.
- **Whistle** (`muorg-web-labs-whistle`, model from
  https://cactuscompute.com/blog/whistle) — enables the Dictation microphone
  button on text inputs (`microphone` icon, `useDictation` composable).

Consumers check `labsAiEnabled && labsXEnabled`, so a model never stays active
while the master switch is off. UI: `LabsSettingsSection.vue` mounted in
`SettingsView.vue` before Development.

## Current state (what we're building on)

- `web-client/src/components/LibrarySearchBar.vue` — the search field
  (`glass-field`, rounded-full, `MageIcon name="search"` left, clear button
  overlaid right). This is where the sparkle button goes.
- `web-client/src/components/MageIcon.vue` — thin re-export of the shared
  `@shared/components/MageIcon.vue` vendored SVG set. Need a `sparkle` glyph
  added there if not present.
- `web-client/src/stores/library.ts` — `tracks`, `searchQuery`,
  `filteredTracks` (normalize + substring match on title/artist/album/
  album_artist). Reuse this matching for tool-call resolution.
- `web-client/src/stores/player.ts` — `playTrack(track, newQueue)`,
  `playNext(track)`, `startShuffleAll(tracks)`. These are the actions the
  tool calls will invoke.
- No existing LLM/AI code anywhere in web-client or server.

## Work items

1. **Dependency + model plumbing** (`web-client/package.json`, new
   `web-client/src/assistant/engine.ts`)
   - Add Cactus's JS package (`cactus` / needle engine) to the web client.
   - Lazy-load the quantized Needle 3 weights (~8–29 MB) on first use, cached
     (Cache API / IndexedDB). Show a one-time "downloading model (~20 MB)"
     state in the overlay.
   - Run inference in a **Web Worker** so the UI never janks.

2. **Sparkle button** (`LibrarySearchBar.vue` + shared `MageIcon` set)
   - Add a sparkle icon button at the right end of the `glass-field`, next to
     the existing clear button (clear stays rightmost when there's text, or
     sparkle sits beside it — decide in implementation).
   - Click toggles the overlay; emit an event up to `App.vue` (or use a tiny
     `stores/assistant.ts` Pinia store for open state, consistent with the
     app's store-per-concern pattern).

3. **Overlay chat window** (new `web-client/src/components/AssistantOverlay.vue`)
   - Anchored popover under the search bar on desktop; bottom-sheet style on
     mobile (reuse patterns from `BottomSheet.vue` / `SearchResultsPanel.vue`).
   - Message list + input + example prompt chips shown when the conversation is
     empty: "Play <song title> by <artist>", "Play the album <name>",
     "Shuffle my library".

4. **Assistant store + tool layer** (new `web-client/src/stores/assistant.ts`,
   `web-client/src/assistant/tools.ts`)
   - System prompt declares tools as JSON schema, e.g.:
     - `play_track(title: string, artist?: string)`
     - `play_album(name: string)`
     - `play_artist(name: string)`
     - `shuffle_all()`
   - On each user message: send conversation + tool schemas to Needle 3, get
     back either text or tool calls.
   - **Resolution with confidence gate:** match the tool-call arguments against
     the library catalog using the same normalize/substring logic as
     `filteredTracks`, plus a fuzzy score. Only auto-execute when the best
     match clears a threshold; otherwise reply with a "Did you mean…?" list of
     clickable candidates (renders `SearchResultCardGrid`-style rows).
   - Execute via `player.playTrack(track, [track])` (or queue/album/artist
     variants), then close or keep the overlay open per settings.

5. **Settings + polish**
   - Toggle in the settings store (`stores/settings.ts` / settings UI) to
     enable/disable the assistant; persist model-download state.
   - Loading/streaming indicator while Needle 3 generates; error state if the
     model fails to load (offer retry).

6. **Tests** (vitest is set up)
   - Unit-test the tool-call → catalog-match → action mapping in
     `tools.ts` (exact match, fuzzy match, ambiguous match → disambiguation,
     no match → ask again). Component test for the overlay open/close and
     example-chip click filling the input.

## Suggested build order

1. ~~Sparkle button + overlay shell (static, example chips)~~ — done: `AssistantOverlay.vue`.
2. ~~Tool layer + catalog matching with tests~~ — done: `assistant/tools.ts` + `tools.test.ts`.
3. ~~Wire Needle 3 engine (model download, status)~~ — done: `assistant/engine.ts`,
   `stores/assistant.ts`, robot-happy button in `LibrarySearchBar.vue` opens the overlay.
4. Settings toggle — done (Labs section). Remaining: streaming tokens, Web Worker
   offload, error retry UI polish.

## Open questions

- Exact Cactus JS package name/version to vendor (`cactus` npm vs. needle
  engine build) — confirm against cactuscompute.com/needle docs when starting.
- Whether the overlay should also work from the mobile bottom search island or
  desktop top bar only (both use `LibrarySearchBar.vue`, so likely both).
- Model size/quality trade-off: smallest quant (8 MB) vs. larger (29 MB).
