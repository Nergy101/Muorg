---
title: Release Notes
sidebar_position: 8
description: Notable changes per Muorg component and release.
---

# Release Notes

Muorg ships as tagged GitHub releases: `v*` for the server, web app and docs images, `desktop-v*` for the desktop app, and `android-v*` for Android. This page summarizes the notable changes per release, per component. Full details are on the [GitHub Releases page](https://github.com/Nergy101/Muorg/releases).

## Server & web v5.x (latest: v5.5.0)

- **v5.5.0** — quality-of-life release: reversible **Smart Transform** with dry-run previews, persistent manifests and rollback; guided **duplicate resolution** that merges metadata, ratings, history and playlists before archiving the duplicate; opt-in **scheduled library refreshes** with per-root intervals, detailed results and retry; opt-in cross-device **Continue Listening** with an explicit paused resume; and a **Ctrl/⌘+K command palette**, with `?` for shortcut help. Adds the corresponding server endpoints and regenerated API clients. Scheduled refresh and Continue Listening are default-off and require server v5.5.0 or newer.
- **v5.4.3** — Wrapped reel: tapping a progress segment (or clicking the card / arrow keys) jumps to that screen and stops the auto-advance so the reel stands still; leaving the Wrapped routes re-arms it (patch for v5.4.2).
- **v5.4.2** — Wrapped fixes: the server backfills the hour-of-day/weekday/heatmap/entity/discovery rollups from existing play history at startup, so those charts are no longer empty for pre-Wrapped listening; the web reel no longer stalls on pointer hover and its arrow/space keys no longer trigger the player shortcuts; daily/weekly charts get a month x-axis, the hour-of-day chart a 0–23 x-axis, and the overview gains a "Listening by month" chart (patch for v5.4.0).
- **v5.4.1** — Settings gets a "See my Wrapped so far" entry that jumps straight to the current year's Wrapped (patch for v5.4.0).
- **v5.4.0** — year-end **Wrapped**: new `GET /api/stats/wrapped` endpoint computes a full year report (totals, top tracks/artists/albums/genres/release years, devices, first discoveries, streak, daily/weekly/hour/weekday stats, a weekday×hour heatmap, ratings and library activity) from the durable rollups, so it keeps answering after raw play history is pruned. The web client gets a Wrapped page at `/wrapped/{year}` (Settings → Wrapped) with a local-only fallback built from the device's own event log when no server is reachable; plays and ratings are now logged locally with a client event id and synced through the regular endpoints, which dedup on `client_event_id` so retries never double-count.
- **v5.3.6** — dependency updates across client, web client, server and Android tooling.
- **v5.1.1** — optional holiday (Christmas) theme, active between Dec 10 and Jan 10.
- **v5.1.0** — **listening profiles**: optional per-profile play history and stats (NER-326), so everyone on a shared server keeps their listening stats separated; server-side stats/database updates and a regenerated OpenAPI spec.
- **v5.0.x** — version alignment: server, web, desktop and Android all at 5.0.0 (the desktop redesign is below under [Desktop 5.0.x](#desktop-50x)).

## Desktop 5.1.x – 5.5.x (latest: desktop-v5.5.0)

- **desktop-v5.5.0** — the five quality-of-life features on desktop: reversible Smart Transform, guided duplicate resolution, scheduled refresh controls, explicit paused Continue Listening, and the Ctrl/⌘+K command palette with `?` shortcut help. The bundled sidecar is **muorg-server 5.5.0**; cast polls and stale autoplay callbacks cannot override a paused handoff.
- **desktop-v5.4.3** — Wrapped reel: selecting a progress segment (or clicking/arrow keys) goes to that screen and stops the auto-advance so the reel stands still; re-entering Wrapped re-arms it (patch for desktop-v5.4.2).
- **desktop-v5.4.2** — Wrapped reel keeps auto-advancing between its screens on desktop (hover no longer pauses it, and arrow/space keys no longer also toggle playback); daily/weekly charts get a month x-axis, hour-of-day a 0–23 x-axis, and the overview a "Listening by month" chart; the bundled sidecar includes the server-side rollup backfill so hour/weekday charts cover older history (patch for desktop-v5.4.0).
- **desktop-v5.4.1** — Settings top links get a "See my Wrapped so far" row (patch for desktop-v5.4.0).
- **desktop-v5.4.0** — year-end **Wrapped** screen (Stats → Wrapped): the same combined report as the web client — totals, top lists, devices, discoveries, streak, daily/weekly/hour/weekday charts, a weekday×hour heatmap, ratings and library activity — with year navigation and a local-only mode when the sidecar/server is unreachable.
- **desktop-v5.3.16** — album view: the active (playing) track's outline no longer gets its top/bottom corners clipped when the first or last track is selected; the outline now follows the track list's rounded corners.
- **desktop-v5.3.15** — search results: the track rows' 3-dots button and right-click now actually open the track context menu (it was rendered in the wrong template branch, so it never appeared).
- **desktop-v5.3.13** — Stats page line charts are taller and render with crisp, unscaled strokes (hover a point for its value), and the holiday **X-mas styling is now a three-way toggle at the top of Appearance** (Auto = Dec 10 – Jan 10, Always on, Off; the choice is remembered). The bundled sidecar is also checked against the *bundled binary's* version at startup, so an outdated server on port 7700 is replaced once instead of on every launch.
- **desktop-v5.3.0** — working **Chromecast casting in both backend modes** (local sidecar and remote server), plus cast-icon theming fixes in the mini-player and player.
- **desktop-v5.3.2** — stats view overhaul and a settings refresh.
- **desktop-v5.3.3 – 5.3.6** — mini-player seek bar only seeks on click/drag (with hover marker), real macOS microphone permission prompts, window title is just "Muorg".
- **desktop-v5.3.7 – 5.3.12** — Linux aarch64 build added to the release pipeline, currently-playing track highlighted on the Queue view, album-style track rows in search results, quick-create playlist from the sidebar "+", mic/camera/screen-share disabled on Linux (WebKitGTK).
- Per-build details on the [GitHub Releases page](https://github.com/Nergy101/Muorg/releases?q=desktop).

## Android 5.x (latest: android-v5.3.0)

- **android-v5.3.0** — regenerated Kotlin models and Retrofit methods for the v5.5.0 API, including typed duplicate-field maps and safe `JsonElement` handling for free-form JSON. **No new Android UI in this release.**
- **android-v5.2.4** — the Wrapped page is now a 3-page reel (overview / top fives / calendar) that auto-advances with an animated swipe; swiping or tapping a progress segment jumps there and pauses the auto-advance. Sections restyled into cards (patch for android-v5.2.3).
- **android-v5.2.3** — fixes a crash when scrolling the Wrapped page to the daily/weekly charts (duplicate list keys) and moves the "Wrapped so far" Settings button to its own row (patch for android-v5.2.2).
- **android-v5.2.2** — Wrapped charts: daily/weekly strips get a month x-axis, the overview a "Listening by month" chart; hour-of-day and weekday charts now fill in for older history thanks to the server-side rollup backfill in v5.4.2 (patch for android-v5.2.0).
- **android-v5.2.1** — the Settings Wrapped button is now labelled "Wrapped so far" (patch for android-v5.2.0).
- **android-v5.2.0** — year-end **Wrapped** screen (Settings → Wrapped): the combined year report from the server with this device's unsynced events merged in, or a local-only report when no server is reachable; plays and ratings are logged locally with a client event id and synced with server-side dedup.
- **android-v5.1.x** — listening profiles support, pairing with the [server & web v5.x](#server--web-v5x-latest-v550) releases.
- **android-v5.0.0 / v5.0.1** — version alignment with the 5.x line; pairs with the [server & web v5.x](#server--web-v5x-latest-v550) releases, including listening profiles.

## Desktop 5.0.x

The desktop app ships on its own `desktop-v*` tags, published separately from the server and web `v*` releases.

- **desktop-v5.0.0** — Desktop App major redesign. The desktop app gets its own major release and its own release pipeline: desktop builds now ship on **`desktop-v*` tags** via a dedicated workflow (`.github/workflows/release-desktop.yml`, cut with `scripts/release-desktop.sh`), so the ~25-minute Tauri matrix for macOS/Windows/Linux no longer rides along on every server or web `v*` release.

- **Desktop App**: full UI redesign matching the web client — new app shell with a collapsible icon-rail sidebar, integrated top bar with full-width search, and a floating glass mini-player.
- **Desktop App**: **Home** with recommended albums and genre-based mixes (4-cover mosaics, colored icons, artist marquee); album cards, artist cards (album mosaic) and compact track rows; sort by year/album/artist and genre filters on every library view.
- **Desktop App**: album and artist detail views with accent-colored actions, clickable artist/album links everywhere, and context menus with View album / View artist.
- **Desktop App**: maximized player with blurred cover backdrop, glass controls panel, and a collapsible queue side panel; dedicated Queue view.
- **Desktop App**: **dynamic accent color** derived from the playing album's cover tints the mini-player, maximized player, progress/volume bars and action buttons; fixed accent presets and card-layout (glass overlay vs. text below) / square-corner album art options in Settings → Appearance.
- **Desktop App**: Statistics page (top tracks/artists/albums per time range, genre and format distribution, tracks per release year) and a rebuilt, collapsible Settings page.
- **Desktop App**: Favorites playlist always pinned on top with a gold star icon; smart playlists work in the detail view; toasts confirm add-to-playlist.
- **All components**: version alignment — server, web, desktop and Android all at **5.0.0**.

## v4.x and earlier

#### v4.6.3

- **Web**: removed the Media Session `seekbackward`/`seekforward` handlers — mice whose back/forward buttons map to those media actions no longer skip the music 10s per click. Keyboard seeking (← / → / J / L) is unchanged.

#### v4.6.2

- **Web**: the queue side panel's collapse chevron in the maximized player now sits small in the glass card's top-right corner — pointing right to expand, left to collapse — and the queue track count moved next to the "Queue" label as "N tracks".

#### v4.6.1

- **Web**: the queue side panel in the maximized player (desktop, wide windows) now has a small chevron tab on the glass card's right edge to collapse and re-expand it; collapsing frees the reserved space so the controls panel returns to its normal width.

#### v4.6.0

- **Web**: the maximized player now shows the queue in a side panel on the right of the glass controls card whenever the window is wide enough (content column ≥ 820px); in art-fullscreen mode a collapsed "Queue" menu in the top right expands to the same list. Both lists support drag-to-reorder (with auto-scroll near the edges), per-track 3-dots actions and remove-from-queue.
- **Web**: fixed the popout miniplayer going silent after track changes while it was open — the mute flag and captured audio track now follow the PiP session across track handoffs.

#### v4.5.2

- **Web**: in an installed iOS PWA, the app shell now gets extra top padding so the iOS 26+ system top fade no longer sits under the header glass and blurs it.

#### v4.5.1

- **Web**: leaving the maximized player while in art-fullscreen (FS) mode now disables FS mode, so the normal sidenav is shown again instead of staying collapsed.

#### v4.4.6

- **Web**: the heart icon in the track bottom sheets (track actions / context menu) is now **filled** when the track is favorited, matching the player view.

#### v4.4.5

- **Web**: player action buttons reordered to **favorite → add to playlist → queue**.
- **Android**: the album backdrop gets the same sideways linear edge fade as the web mobile album view.

#### v4.4.4

- **Web**: fullscreen player polish — full-bleed backdrop with the sidebar floating above it as frosted glass, sidenav auto-collapses in the maximized player and FS mode, album title shown after the artist in FS mode, next-track button right of the progress ring, the whole collapsed sidebar is clickable to expand, and album track-list play buttons / format pills use the album's own art colour.

#### v4.4.3

- **Web**: FS player refinements — fullscreen backdrop at lg, floating Muorg brand top-left with expandable menu, sideways fade kept in FS mode, album view backdrop vignette becomes a sideways fade, and the phone-only bottom padding is dropped from the desktop transport row.

#### v4.4.2

- **Android**: home-screen widgets fully implemented; blurred cover backdrop for the album screen and maximized player, matching web mobile; widget tint and PendingIntent fixes.
- **Web**: player backdrop fixes — restored the radial/soft edge fade, bareless routes (player / connect / player-queue) run full-bleed below lg, and the backdrop fills the pane on wide desktop without the cover sliding behind the controls on short viewports.

#### v4.4.1

- **Web**: the collapsed sidebar keeps its full width, and the mini-player volume control only appears when the sidebar is collapsed.

#### v4.4.0

- **Web + Android**: player UI parity — mobile fullscreen mode and layout parity across web and Android.

#### v4.3.0

- **All clients**: the updated **Mage icon set** everywhere — web and desktop now share one vendored set (`src/assets/mage-icons/`), the desktop client switched from Feather to Mage, and Android replaced its Material icons with Mage vector drawables generated from the same SVGs.
- **Web**: the desktop player view shows **queue**, **add to playlist** and **favourite** controls in a pill left of the sound slider.

#### v4.2.0

- **Server + all clients**: the stream token moved from the query string to the path — audio now streams from `GET /stream/{token}/{id}` instead of `/stream?id=…&token=…`, keeping tokens out of URLs and logs. The OpenAPI spec and all generated clients (web, desktop, Android) were regenerated to match.
- **Web**: the search page is now a fixed, centered 900px column at every window width, so the search bar stays evenly wide instead of stretching with the window.
- **Web**: on desktop, the library search bar moved from the floating bottom bar to the top of the Library view; mobile keeps it in the bottom bar.

#### v4.1.1

- **Web**: clicking **Search** in the desktop sidebar auto-focuses the search input, so you can type immediately.

#### v4.1.0

- **Android**: search history is no longer written on every keystroke — a query is recorded when you press Search (Enter) or pick a result track, so typing "the quick brown fox" yields one history pill instead of seven.
- **Android**: the Settings info section now shows the **server version** (read from the `X-Muorg-Version` header on `/api/health`), so you can see at a glance whether the server is behind the app.
- **Android + Server**: a new **Update server** row in Settings asks the server to check GitHub for a newer release. New `POST /api/admin/update` endpoint returns `up_to_date` / `update_available` with the exact `docker pull` + `docker compose up -d` command, since the server ships as a Docker image and a running container cannot pull its own replacement.

#### v4.0.5

- **All components**: version alignment — server, web and Android all at 4.0.5.
- **Web + Android**: album rows show a small cover; playlist screens get a top download button and a play/shuffle row; album detail redesigned with full-width title, subtitle, action buttons and a 3-dots bottom sheet; statistics charts put the track/artist title above the bar (Android bins the track-length chart into at most ~12 bars).

#### v4.0.4

- **Web**: all in-place context menus and dropdowns replaced with bottom sheets.
- **Web**: home shelves fill the viewport (shelf cap = grid columns, mixes = 2 rows).
- **Android + Web**: settings parity — Android settings match the web client; the web library regains the album-list layout.

#### v4.0.3

- **Android**: the track sheet now matches the web track context menu — rating stars, play next, queue, download, select, delete. Album context menus get a filled play button with the cover colour, add-to-queue and view-album.
- **Android + Web**: Reports and Statistics moved above the collapsible sections in Settings; the Android settings screen shows the Muorg logo centred at the top; Android dropdown menus replaced with bottom sheets; downloaded badge next to the track count on playlist and album cards.

#### v4.0.2

- **Android**: web parity pass — library top bar, playlist sort, collapsible settings sections and a statistics screen with real charts.

#### v4.0.1

- **Web**: iOS 26 top-edge blur removed (black-translucent status bar dropped); search placeholder and empty state on Android.

#### v4.0.0

- **All components**: new vinyl-orc logo on every surface, including the docs site.

#### v3.4.3

- **Web App**: the album view now uses the dominant colour picked from the album cover — the same colour the maximized player derives when that album is playing — for the big play button and the lossless (FLAC) format badges in the album's track list.
- **Web App**: the cover backdrop on the maximized player and the album overview is sharper (blur 40px → 24px), and on mobile the maximized player's backdrop runs edge to edge without the vignette fade.
- **Desktop App**: internal refactor — shared utils/components live in the top-level `src/` tree (`@shared`) and the desktop client's imports were updated to match. No behaviour change.

#### v3.4.2

- **Server**: new `DELETE /api/tracks/{id}` endpoint — deletes the track's file (local library or S3) and its database row with cascades, and invalidates the cached cover art.
- **Web App**: Reports — count badges now appear only on issue reports (missing metadata, duplicates, missing album cover); Recently played and Most played no longer show counts. The Duplicates report has a **Delete from server** button per track, with a confirmation dialog.
- **Web App**: the maximized player and the album overview now share one cover-derived backdrop — the blurred album cover stretched fullscreen with edges masked into the background. On desktop the album backdrop fades into the sidebar/background `#1C1917` (mobile keeps the plain theme background), and the maximized player's edges fade the same way instead of ending in a hard seam. The artist page was rebuilt for wide screens (all sections share one 900px column), the player's sleep-timer/actions pill moved underneath the transport buttons on desktop, and the non-functional Chromecast button was hidden in the web client.

#### v3.4.1

- **Web + Android**: search screen polish — recent-results header/row padding aligned, cover tile background while artwork loads, the playing row shows its cover with an equalizer overlay instead of replacing it, and playing a track no longer reorders recent search results.
- **Shared API client**: request bodies are now read via `clone().text()` unconditionally — Firefox's `Request.body` is `null`, which sent empty POST/DELETE bodies (server `400 EOF`) and broke favorites and other writes.

#### v3.4.0

- **Web + Android**: new **Search** tab and screen — a search bar on top with recent searches/results as track rows. First tap opens the Search screen; a second tap while on it focuses the input and opens the keyboard. Recent search results are persisted (web settings store, Android SharedPreferences).

#### v3.3.0

- **Server**: WAV support — scanning, tag reading and tag editing now cover `.wav` files. Tags are written to the WAV's ID3 chunk (what DJ software and taggers use), with RIFF LIST/INFO read as a fallback and copied into the new ID3 tag on the first edit so no fields disappear; every other chunk (audio, cue points, smpl, bext, iXML) is left byte-for-byte as it was. Streaming and casting send WAV through the existing MP3 transcode path, like FLAC. Also fixes editing "featuring" on ID3 files: it removed every TXXX frame (catalogue numbers, Discogs IDs, …) and now removes only TXXX:FEATURING.
- **Desktop App**: WAV support end to end — `.wav` files show up in the library and play, the metadata editor reads and writes their tags, and Chromecast sessions transcode them like FLAC.
- **Web App**: playlists can be sorted by title, artist or added date (ascending/descending) from the playlist header, and the Home header has a **Shuffle all** button. WAV files play and stream like FLAC. Fixed iOS playback stalling on the lock screen — auto-advance now keeps working when the screen is locked.
- **Android**: no new Android release in this cycle — see the [Android release notes](#android-32x--43x) (android-v3.3.8 through android-v3.5.0 shipped since v3.2.4). WAV support landed in android-v3.5.0.

#### v3.2.4

- **Desktop App**: the app now checks the bundled server (sidecar) on every launch and replaces an outdated one. A sidecar left running by a previous version (after an auto-update, say) used to keep port 7700, so the new app silently talked to the old server — which is why Chromecast kept failing after updating to v3.2.3. Only a process named `muorg-server` is ever stopped; anything else on the port is left alone. The sidebar's tab bar no longer squeezes or wraps its tabs when the sidebar is narrow: it scrolls horizontally (mouse wheel works too) and keeps the active tab in view.
- **Server**: `GET /api/health` now sends an `X-Muorg-Version` header with the server's version, which the desktop app uses to detect an outdated sidecar. The response body is unchanged.

#### v3.2.3

- **Desktop App**: fixed connecting to Chromecast devices — devices showed up in the cast menu but clicking them did nothing (see Server below). Fixed favoriting: clicking the heart before the playlists finished loading created a duplicate "Favorites" playlist and the heart reverted on the next refresh, so favorites appeared broken in both local and online mode; the playlist list is now loaded first, so a favorite always lands in the one real Favorites playlist. Mouse-drag text selection is now disabled app-wide (form fields stay selectable and editable). The Connection settings tab no longer renders underneath the other tabs — four panels had fragment template roots (Teleport siblings and stray comments), which `v-show` cannot hide. Exporting a playlist to M3U now writes the file into the chosen output folder through the Tauri fs plugin; the previous blob-URL download never fired in the desktop webview and ignored the picked folder.
- **Server**: when the API listener is loopback-only (the desktop app's sidecar binds `127.0.0.1`), the server now also binds a second, all-interfaces listener that serves only the token-protected `/stream/{token}/{id}` route, so Chromecast devices on the LAN can fetch the audio a cast session points them at. `/api/*` stays loopback-only behind the API key. This is what made Chromecast devices appear in the desktop app but do nothing when clicked.

#### v3.2.2

- **Web App**: added an **Offline mode** toggle in Settings → Playback (mirroring the Android app) — when on, the player makes no network calls and only plays downloaded tracks, with a "Not downloaded" message for anything else. Settings gained an **Offline** section showing cached tracks, storage used and downloaded playlists, with a clear-cache action. The background auto-download of recent plays no longer toasts on failure (a track whose file is missing on the server used to nag "Offline download failed (404)" on every page load), and an explicit download now says the server could not find the track's file instead of a bare 404. Downloaded tracks now actually play offline: the service worker's `/stream/` route never matched cross-origin server URLs (workbox only matches a cross-origin URL when the regex matches at index 0), so cached tracks silently fell through to the network, and the server's `Vary: Accept-Encoding` header defeated Cache API matching — both fixed. A cold deep-link to a playlist no longer shows "No tracks" when the playlists list was still loading.
- **CI**: the VPS deploy no longer races the release build — it now runs after the Release workflow completes, so a `v*` tag deploys the image it just built instead of the previous one.

#### v3.2.1

- **Web App**: fixed adding songs to favorites and playlists — the API transport now rebuilds requests with an explicit body instead of cloning the Request object, which some browsers silently dropped on cross-origin POST/PATCH/DELETE calls. Add-to-playlist actions now show an error toast and revert the optimistic UI on failure instead of failing silently. Favorites toggle shows a confirmation toast again. The Playlists bottom-nav icon is now a library-music icon.
- **Android**: consistent add-to-playlist conflict checking across all screens (library, album, playlist, player); rename-file action in the track menu with a pre-flight collision check; Playlists bottom-nav icon is now a library-music icon.

#### v3.2.0

- **All components**: coordinated release implementing the handoff-audit decisions across the server, desktop, web app and Android client.

## Android 3.2.x – 4.3.x

The Android app ships on its own `android-v*` tags, published separately from the server and desktop.

- **android-v4.5.7** — removed the custom worried-Orc pull-to-refresh indicator (head image and "Shaking the crates…" text) on Library and Playlists; pull-to-refresh now uses the standard Material spinner.
- **android-v4.5.6** — the Janitor easter egg (five taps on the Muorg logo) now also wakes on the Library screen, serving catalog-wide dust report lines (tracks, albums, artists, never-played, top artist this month, added this week), while the Playlists Janitor serves playlist-specific lines (how many playlists you keep, biggest, smallest, empty ones, total tracks filed); the worried-Orc pull-to-refresh indicator now only appears once you actually pull down, instead of floating at the top during automatic loads.
- **android-v4.5.5** — fix: tapping play/pause, next or previous on the Now Playing widget no longer crashes the app. A widget receiver cannot bind to the playback service, so those buttons now open Muorg and the app performs the action itself (works on cold start too); the favorite button still toggles directly from the widget.
- **android-v4.5.4** — branded Orc UI moments across the app: logo spinner on every loading indicator, Orc loading screen with cycling lines on full-screen loads, "Munching on metadata…" meter on scans, worried-Orc pull-to-refresh on Library and Playlists, and mood-based snackbars (happy Orc for wins, worried Orc for errors). Easter egg: tap the Muorg logo five times (Home or Settings) to wake the Janitor on the Playlists screen, who serves a dust report built from your real library stats.
- **android-v4.5.3** — Now Playing widget gains a stacked layout for widgets two or more rows tall, with the album art filling the widget as a blurred, dimmed backdrop behind a rounded cover; in the player, toggling favourite is silent on success and the heart pops with a small animation, and the header actions are ordered favourite, add-to-playlist, queue, menu.
- **android-v4.5.2** — Recently Played widget: tapping a row opens Muorg and plays the whole list shown in the widget starting at that track (previously it played only that one song, and did nothing if the app was not running).
- **android-v4.5.1** — widgets: the Now Playing play/pause, next and previous buttons no longer crash the app; the full controls now fit at two rows tall, the like button moves next to the title when the widget is too narrow for it (and hides when even that does not fit), and a small Muorg logo sits in the corner; the Recently Played widget shows the playing track at the top and updates live; Library layout button toggles grid/list and the bottom tab row stays visible while scrolling.
- **android-v4.5.0** — redesigned onboarding (welcome, connect server, local folders) with a one-time scanning screen; the app is now dark only, with a new "Override dynamic colors" option that lets Material You win over the playing album's colors (including the player sheet), and the playing album's accent now colors primary buttons app-wide; full-screen player with a lighter backdrop, a play/pause ring, Next and the menu moved; the queue reorders by holding and dragging (also across "Your queue"), has a 3-dots menu per track, and can be dragged down to close; indeterminate loading bar while a song loads; redesigned album header with smaller, name-on-cover artist search cards, recent artists in search, and the keyboard closing on search; covers instead of index numbers in mixes; choosing the server now sets the music source to the server.
- **android-v4.3.0** — all Material icons replaced with the Mage set (see [v4.3.0](#v430)).
- **android-v4.2.0** — version alignment with the v4.2.0 server/web/desktop release; stream URLs use the new `/stream/{token}/{id}` path (see [v4.2.0](#v420)).
- **android-v4.1.0** — search history only records real searches (Enter / result pick); Settings shows the server version and an Update server row (see [v4.1.0](#v410)).
- **android-v4.0.5** — album rows with small covers, playlist download button and play/shuffle row, redesigned album detail, statistics chart polish (see [v4.0.5](#v405)).
- **android-v4.0.4** — settings parity with the web client (see [v4.0.4](#v404)).
- **android-v4.0.3** — track sheet matches the web context menu; bottom sheets; downloaded badges (see [v4.0.3](#v403)).
- **android-v4.0.2** — web parity: library top bar, playlist sort, collapsible settings, real statistics charts (see [v4.0.2](#v402)).
- **android-v3.6.1** — search screen polish and the Firefox empty-body write fix (see [v3.4.1](#v341)).
- **android-v3.6.0** — Search tab and screen (see [v3.4.0](#v340)).
- **android-v3.5.0** — WAV support: `.wav` files play from the server and from local folders, and show the highlighted lossless format badge next to FLAC. Server streams of WAV (like FLAC) go through the MP3 transcode path, so seeking re-requests the stream at the offset and Chromecast gets the right content type. Also updates Gradle to 9.8.2, kotlinx-serialization-json to 1.12.0 and the Cast framework to 23.0.0.
- **android-v3.4.0** — UI/UX pass: every screen now slides up over the previous one as a solid page, and phones are locked to portrait while tablets get multi-column grids, a centred bottom bar and a side-by-side Player. Failures now show a snackbar instead of failing silently, removals from playlists and the queue offer Undo, and deleting a playlist or removing a local folder asks first. Long album titles no longer show two copies at once, touch targets are 48dp, Library scroll-to-current works in track view, search history only keeps real searches, Home shelves refresh independently and show placeholders while loading, a failed re-connect no longer wipes working server credentials, and Settings has a "Check for updates" row. The home-screen widget now follows playback and its buttons work.
- **android-v3.3.14** — once the app is exempt from battery optimization, the "Playback stops automatically?" row and its button are hidden under Settings > Playback instead of showing a disabled "Already exempt" button.
- **android-v3.3.13** — fixed the "Update available" button never appearing: the update check now finds the newest Android release by comparing versions instead of trusting the order of GitHub's releases list.
- **android-v3.3.12** — in local folders mode the "Offline mode" setting is hidden under Settings > Playback, since local folders are already on the device and the toggle has no effect there.
- **android-v3.3.11** — when an update is available, an "Update available" button appears next to the app version in Settings and opens that release's page for an easy download. The update check now looks at the newest Android release specifically, instead of whichever release GitHub happens to list as latest.
- **android-v3.3.10** — fixed playback stopping at the end of a song with the screen off: a wake lock now keeps local playback advancing to the next track, and a foreground service keeps the app alive while casting to a Chromecast so the next track still loads. Added an "Exempt from battery optimization" button under Settings > Playback, and removed the screen-shrinking animation on the back gesture.
- **android-v3.3.9** — in local mode the Home page now scans the selected folder automatically after setup: a full-screen loader with the scanner bar shows while the first scan runs and hides itself once the library is filled. Scans are serialized app-wide, so Home and Library can no longer scan at the same time.
- **android-v3.3.8** — fixed the favorites toast saying "Already in favorites" when adding a song that wasn't favorited; playlists can be sorted by added date, title or artist, with an ascending/descending switch under the Play/Shuffle buttons; the player's favorite button shows a filled heart when the song is favorited.
- **android-v3.3.7** — in local mode the playlist download button is hidden and playlist cards show mosaic covers.
- **android-v3.3.6** — consistent add-to-playlist conflict checking across library, album, playlist and player screens; rename-file action in the track menu with a pre-flight collision check; Playlists bottom-nav icon is now a library-music icon.
- **android-v3.3.5** — downloaded playlists keep up with the server: when songs are added to one, they are downloaded automatically in the background, right after you add them in the app and within about 15 minutes for changes made elsewhere.
- **android-v3.3.4** — fixed the visual glitch on Android 16 when swiping back from Settings: the screen no longer shrinks into the home screen with its contents showing through. Settings, Player and Queue now slide down with the back gesture, and Settings and Library have an opaque background.
- **android-v3.3.3** — fixed the seek bar: the thumb can be grabbed and dragged again and tapping the bar seeks. The home header logo is back in its real colours.
- **android-v3.3.2** — fixed the queue and the playing track disagreeing (one song's audio with another song's artwork); queue edits are now applied one at a time and re-checked against the player.
- **android-v3.3.1** — larger seek touch area; the wave stops as soon as you touch the bar.
- **android-v3.3.0** — home header with the Muorg brand and a **Shuffle all** button.
- **android-v3.2.9** — the player's add-to-playlist button opens the playlist picker.
- **android-v3.2.8 / v3.2.7** — wave-animated seek line: it ripples behind the thumb while playing and straightens when paused or dragged.
- **android-v3.2.6 / v3.2.5** — the loading bar no longer flickers during playback and now animates while buffering.
- **android-v3.2.4** — a loading bar while a track streams in.
- **android-v3.2.3** — mini player artwork inset so it no longer breaks the island lines.
- **android-v3.2.2** — swipe down to dismiss the full player; tapping a second song no longer restarts the one already playing; dragging a track to the top of an empty queue starts your queue; offline mode shows only downloaded albums and tracks, with a placeholder on Home; 3-dots track menus on playlist and mix rows.
- **android-v3.2.1** — dragging a track across the **Your queue** / **Up next** divider moves it to the other section; offline mode is a hard, self-contained mode.

#### v3.1.1

- **Server**: deterministic track ordering when pagination sort keys are tied.
- **Desktop**: distinguish same-titled albums by album artist.
- **Web App**: improve connection-form labels, API-key visibility accessibility, and connection-error announcements.
- **Android**: retain previously loaded report results and show a refresh warning if reports cannot be refreshed. APK is published separately as `android-v3.1.1`.

#### v2.33.1

- **Web App**: Development section in Settings with a link to the GitHub repo

#### v2.33.0

- **Server**: S3-compatible **cloud storage** — index and stream music from Hetzner Object Storage, Cloudflare R2, Backblaze B2, Wasabi, MinIO, or AWS S3 (`[[library.remotes]]`)
- **Server**: remote library scanner, cover cache for cloud tracks, range-passthrough streaming
- **Server**: metadata write, backup, restore, and rename for cloud tracks

#### v2.32.x

- **v2.32.7** — Web App: disable double-tap-to-zoom in the PWA shell
- **v2.32.6** — Web App: dashboard nav icon, square playlist grid, pin playlists to top
- **v2.32.5** — Web App: favorite heart bounce animation, queue button moved to quick actions
- **v2.32.4** — Web App: fix missing list-view icon
- **v2.32.3** — Web App: switch to Mage Icons, player background stretched over top inset
- **v2.32.2** — Web App: disc icon for the library tab
- **v2.32.1** — Web App: new queue icon, keep library scroll position when navigating back
- **v2.32.0** — Web App: swipe between tabs, queue nav item dropped from the bottom bar

#### v2.31.x

- **v2.31.1** — Web App: full-width layout on desktop, capped single-column content
- **v2.31.0** — Web App: layout grows out on tablet and desktop

#### v2.30.x

- **v2.30.7** — Web App: larger artwork and quick actions on the player screen
- **v2.30.6** — Web App: back chevron on the queue and player screens
- **v2.30.5** — Web App: freeze now-playing bars while playback is paused
- **v2.30.4** — Web App: bottom nav padding tweaks
- **v2.30.3** — Web App: lift the bottom nav clear of the home indicator
- **v2.30.2 / v2.30.1** — Web App: bottom nav flush against the screen edge
- **v2.30.0** — Web App: icon-only bottom nav with safe-area offsets; tighter player/queue for mobile; per-component release pipeline

#### v2.29.0

- **Web App**: mirror the Android client as a mobile-first **PWA**; VPS deploy workflow

#### v2.28.0

- **Web + Server**: mobile-first revival (NER-128–134)

#### v2.27.0 and earlier

See the [GitHub Releases page](https://github.com/Nergy101/Muorg/releases) for older releases.

---

### Versioning policy

Docs are **unversioned** and always describe the latest release. See [Versioned docs](/docs/development#docs-versioning); a frozen snapshot is only reintroduced deliberately for a breaking change that older versions still need documented.
