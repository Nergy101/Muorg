import { createRouter, createWebHashHistory } from "vue-router";
import { isConnected } from "./api/client";
import { navTransition, resolveNavTransition } from "./composables/useNavTransition";
import { useLibraryStore } from "./stores/library";
import { useOfflineStore } from "./stores/offline";
import { usePlaylistStore } from "./stores/playlists";

import ConnectView from "./views/ConnectView.vue";
import HomeView from "./views/HomeView.vue";
import SearchView from "./views/SearchView.vue";
import LibraryView from "./views/LibraryView.vue";
import AlbumDetailView from "./views/AlbumDetailView.vue";
import AlbumEditView from "./views/AlbumEditView.vue";
import TrackEditView from "./views/TrackEditView.vue";
import ArtistDetailView from "./views/ArtistDetailView.vue";
import PlaylistsView from "./views/PlaylistsView.vue";
import PlaylistDetailView from "./views/PlaylistDetailView.vue";
import QueueView from "./views/QueueView.vue";
import PlayerView from "./views/PlayerView.vue";
import PlayerQueueView from "./views/PlayerQueueView.vue";
import SettingsView from "./views/SettingsView.vue";
import ReportsView from "./views/ReportsView.vue";
import ReportDetailView from "./views/ReportDetailView.vue";
import SmartTransformView from "./views/SmartTransformView.vue";
import PathFormatsView from "./views/PathFormatsView.vue";
import StatsView from "./views/StatsView.vue";
import WrappedOverviewView from "./views/WrappedOverviewView.vue";
import WrappedTopView from "./views/WrappedTopView.vue";
import WrappedCalendarView from "./views/WrappedCalendarView.vue";
import ErrorView from "./views/ErrorView.vue";

/**
 * Loads the catalog + playlists exactly once per connected session.
 * Owned by the router so cold boot, hash deep-links and the post-connect
 * redirect all funnel through the same place.
 */
export async function loadData(): Promise<void> {
  const lib = useLibraryStore();
  const playlistStore = usePlaylistStore();
  const offline = useOfflineStore();
  // Scan the offline cache first so the banner and cached playback resolve
  // correctly even when the server is unreachable.
  await offline.init();
  await Promise.all([lib.loadLibrary(), playlistStore.loadPlaylists()]);
  // Top up the automatic recent-plays cache in the background (Q11).
  void offline.refreshRecentCache();
}

/**
 * Position in the navigation stack. The transition between two routes is chosen
 * by comparing depths: deeper is a push, shallower a pop, equal a sibling move.
 * `modal` opts out and rises from the bottom instead.
 */
export type NavDepth = number | "modal";

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", redirect: "/home" },
    { path: "/connect", name: "connect", component: ConnectView, meta: { depth: 0 } },
    { path: "/home", name: "home", component: HomeView, meta: { depth: 0 } },
    { path: "/search", name: "search", component: SearchView, meta: { depth: 0 } },
    { path: "/library", name: "library", component: LibraryView, meta: { depth: 0 } },
    {
      path: "/album/:albumKey",
      name: "album",
      component: AlbumDetailView,
      props: true,
      meta: { depth: 1 },
    },
    // Metadata editors: pushed from the album page's 3-dots menu and from the
    // album editor's track list.
    {
      path: "/album/:albumKey/edit",
      name: "album-edit",
      component: AlbumEditView,
      props: true,
      meta: { depth: 2 },
    },
    {
      path: "/track/:trackId/edit",
      name: "track-edit",
      component: TrackEditView,
      props: true,
      meta: { depth: 2 },
    },
    {
      path: "/artist/:name",
      name: "artist",
      component: ArtistDetailView,
      props: true,
      meta: { depth: 1 },
    },
    { path: "/playlists", name: "playlists", component: PlaylistsView, meta: { depth: 0 } },
    {
      path: "/playlist/:id",
      name: "playlist",
      component: PlaylistDetailView,
      props: true,
      meta: { depth: 1 },
    },
    { path: "/queue", name: "queue", component: QueueView, meta: { depth: 1 } },
    { path: "/player", name: "player", component: PlayerView, meta: { depth: "modal" } },
    // A client-side, ephemeral mix: rendered by the playlist detail view with
    // a Save affordance instead of the server-backed playlist actions.
    {
      path: "/mix/:id",
      name: "mix",
      component: PlaylistDetailView,
      props: true,
      meta: { depth: 1 },
    },
    // Sits at the same depth as /queue: a page pushed over the player sheet,
    // and a plain pop back to it.
    {
      path: "/player/queue",
      name: "player-queue",
      component: PlayerQueueView,
      meta: { depth: 1 },
    },
    { path: "/settings", name: "settings", component: SettingsView, meta: { depth: 0 } },
    // Reached from Settings and the desktop rail rather than the bottom nav:
    // five tabs on a phone is a crowd, and reports are an occasional errand.
    { path: "/reports", name: "reports", component: ReportsView, meta: { depth: 1 } },
    {
      path: "/reports/:kind",
      name: "report",
      component: ReportDetailView,
      props: true,
      meta: { depth: 2 },
    },
    {
      path: "/smart-transform",
      name: "smart-transform",
      component: SmartTransformView,
      meta: { depth: 1 },
    },
    {
      path: "/path-formats",
      name: "path-formats",
      component: PathFormatsView,
      meta: { depth: 1 },
    },
    { path: "/stats", name: "stats", component: StatsView, meta: { depth: 1 } },
    // Year-end Wrapped reel — three screens as separate routes that
    // auto-advance like a story. The year is an optional route param so past
    // years deep-link (e.g. /wrapped/2026/top).
    {
      path: "/wrapped/:year?",
      name: "wrapped",
      component: WrappedOverviewView,
      props: true,
      meta: { depth: 1 },
    },
    {
      path: "/wrapped/:year?/top",
      name: "wrapped-top",
      component: WrappedTopView,
      props: true,
      meta: { depth: 1 },
    },
    {
      path: "/wrapped/:year?/calendar",
      name: "wrapped-calendar",
      component: WrappedCalendarView,
      props: true,
      meta: { depth: 1 },
    },
    // Error pages. 403/500/503 are addressable so the app can send people there
    // (and so they can be previewed); anything unknown lands on the 404.
    {
      path: "/error/:code(403|500|503)",
      name: "error",
      component: ErrorView,
      props: true,
      meta: { depth: 1 },
    },
    {
      path: "/:pathMatch(.*)*",
      name: "not-found",
      component: ErrorView,
      props: { code: "404" },
      meta: { depth: 1 },
    },
  ],
});

router.beforeEach((to) => {
  const connected = isConnected();
  if (!connected && to.name !== "connect") return { name: "connect" };
  if (connected && to.name === "connect") return { name: "home" };

  if (connected) {
    const lib = useLibraryStore();
    if (lib.tracks.length === 0 && !lib.loading) void loadData();
  }
  return true;
});

// Classify the move before the shell re-renders, so <Transition> gets the name
// that matches the direction of travel. afterEach only fires on a confirmed
// navigation, and the routed component swaps after it, so this is never stale.
router.afterEach((to, from) => {
  navTransition.value = resolveNavTransition(to, from);
});

export default router;
