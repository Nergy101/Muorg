package nl.muorg.android.ui.navigation

import androidx.compose.animation.AnimatedContentScope
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.FastOutLinearInEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.navigation.NamedNavArgument
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable as navComposable
import androidx.navigation.navArgument
import coil.ImageLoader
import nl.muorg.android.ui.player.PlayerViewModel
import nl.muorg.android.ui.screen.album.AlbumDetailScreen
import nl.muorg.android.ui.screen.artist.ArtistScreen
import nl.muorg.android.ui.screen.connect.ConnectScreen
import nl.muorg.android.ui.screen.home.HomeScreen
import nl.muorg.android.ui.screen.library.LibraryScreen
import nl.muorg.android.ui.screen.metadata.AlbumEditScreen
import nl.muorg.android.ui.screen.metadata.TrackEditScreen
import nl.muorg.android.ui.screen.player.PlayerScreen
import nl.muorg.android.ui.screen.playlist.PlaylistAlbumsScreen
import nl.muorg.android.ui.screen.playlists.PlaylistsScreen
import nl.muorg.android.ui.screen.reports.ReportDetailScreen
import nl.muorg.android.ui.screen.search.SearchScreen
import nl.muorg.android.ui.screen.reports.ReportsScreen
import nl.muorg.android.ui.screen.stats.StatsScreen
import nl.muorg.android.ui.screen.scanning.ScanningScreen
import nl.muorg.android.ui.screen.switching.SwitchingScreen
import nl.muorg.android.ui.screen.settings.SettingsScreen
import nl.muorg.android.ui.screen.welcome.WelcomeScreen
import nl.muorg.android.ui.screen.wrapped.WrappedScreen

/**
 * One sheet-style transition for every route: the new page rises over the old.
 * No alpha on either spec — a translucent sheet shows the page beneath through
 * it and the two read as one mixed-up screen.
 */
private val sheetEnter: EnterTransition =
    slideInVertically(
        initialOffsetY = { it },
        animationSpec = spring(dampingRatio = 0.85f, stiffness = 380f),
    )

private val sheetPopExit: ExitTransition =
    slideOutVertically(
        targetOffsetY = { it },
        animationSpec = tween(280, easing = FastOutLinearInEasing),
    )

/**
 * Every route draws on an opaque background. The app background lives once
 * behind the whole NavHost and most screens are transparent, so while two
 * routes are composed at once during a transition the old one showed through
 * the new one.
 */
private fun NavGraphBuilder.composable(
    route: String,
    arguments: List<NamedNavArgument> = emptyList(),
    content: @Composable AnimatedContentScope.(NavBackStackEntry) -> Unit,
) {
    navComposable(route = route, arguments = arguments) { entry ->
        Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
            content(entry)
        }
    }
}

/**
 * Every route in the app, and the transitions between them.
 *
 * Split out of [NavGraph], which was a 457-line composable holding the route
 * table, the bottom island, the cast HUD and the scroll-collapse plumbing at
 * once. What is left there is the chrome around this.
 */
@Composable
fun MuorgNavHost(
    navController: NavHostController,
    navViewModel: NavViewModel,
    playerViewModel: PlayerViewModel,
    baseUrl: String,
    imageLoader: ImageLoader,
    onOpenQueue: () -> Unit,
) {
    // "Reduce motion" (settings) swaps the sheet slide for instant swaps.
    val reduceMotion by navViewModel.reduceMotion.collectAsStateWithLifecycle()
    NavHost(
        navController = navController,
        startDestination = Screen.Welcome.route,
        // One sheet-style transition for every route: the new page rises over
        // the stationary old one; back slides it down again.
        enterTransition = { if (reduceMotion) EnterTransition.None else sheetEnter },
        exitTransition = { ExitTransition.None },
        popEnterTransition = { EnterTransition.None },
        popExitTransition = { if (reduceMotion) ExitTransition.None else sheetPopExit },
        predictivePopEnterTransition = { EnterTransition.None },
        predictivePopExitTransition = { if (reduceMotion) ExitTransition.None else sheetPopExit },
    ) {
        composable(Screen.Welcome.route) {
            WelcomeScreen(
                onNavigateToLibrary = {
                    // "Open on last tab" (settings) lands on the last visited
                    // bottom-nav tab instead of always Home.
                    navController.navigate(navViewModel.resolveStartTab()) {
                        popUpTo(Screen.Welcome.route) { inclusive = true }
                    }
                },
                onNavigateToRemoteSetup = {
                    navController.navigate(Screen.Connect.route)
                },
                onNavigateToScanning = {
                    navController.navigate(Screen.Scanning.route) {
                        popUpTo(Screen.Welcome.route) { inclusive = true }
                    }
                },
            )
        }

        composable(Screen.Home.route) {
            HomeScreen(
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onOpenAlbum = { albumName ->
                    navController.navigate(Screen.AlbumDetail.createRoute(albumName))
                },
                onOpenMix = { mixId ->
                    navController.navigate(Screen.MixDetail.createRoute(mixId))
                },
                onViewArtist = { artistName ->
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
            )
        }

        composable(Screen.Search.route) {
            SearchScreen(
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onAlbumClick = { albumName ->
                    navController.navigate(Screen.AlbumDetail.createRoute(albumName))
                },
                onViewArtist = { artistName ->
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
                searchFocusSignal = navViewModel.searchFocusSignal,
            )
        }

        composable(
            route = Screen.MixDetail.route,
            arguments = listOf(navArgument("mixId") { type = NavType.IntType }),
        ) { backStackEntry ->
            nl.muorg.android.ui.screen.mix.MixDetailScreen(
                mixId = backStackEntry.arguments?.getInt("mixId") ?: -1,
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onBack = { navController.popBackStack() },
                onViewArtist = { artistName ->
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
                onViewAlbum = { albumName ->
                    navController.navigate(Screen.AlbumDetail.createRoute(albumName))
                },
            )
        }

        composable(Screen.Connect.route) {
            ConnectScreen(
                onConnected = {
                    // First-time source: scan / wait for the server before
                    // the app opens, instead of landing on a half-empty Home.
                    navController.navigate(Screen.Scanning.route) {
                        popUpTo(0) { inclusive = true }
                    }
                },
                onBack = { navController.popBackStack() },
            )
        }

        composable(Screen.Scanning.route) {
            ScanningScreen(
                playerViewModel = playerViewModel,
                onFinished = {
                    navController.navigate(navViewModel.resolveStartTab()) {
                        popUpTo(Screen.Scanning.route) { inclusive = true }
                    }
                },
            )
        }

        composable(Screen.Switching.route) {
            SwitchingScreen(
                onFinished = {
                    navController.navigate(navViewModel.resolveStartTab()) {
                        popUpTo(Screen.Switching.route) { inclusive = true }
                    }
                },
            )
        }

        composable(
            route = Screen.Library.route,
            arguments = listOf(navArgument("artistFilter") {
                type = NavType.StringType
                nullable = true
                defaultValue = null
            }),
        ) { backStackEntry ->
            val artistFilter = backStackEntry.arguments?.getString("artistFilter")
            LibraryScreen(
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                artistFilter = artistFilter,
                onAlbumClick = { albumName ->
                    navController.navigate(Screen.AlbumDetail.createRoute(albumName))
                },
                onOpenQueue = onOpenQueue,
                onViewArtist = { artistName ->
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
                scrollToActiveSignal = navViewModel.scrollToActiveSignal,
            )
        }

        composable(
            route = Screen.AlbumDetail.route,
            arguments = listOf(
                navArgument("albumName") { type = NavType.StringType },
                navArgument("playlistId") { type = NavType.IntType; defaultValue = -1 },
            )
        ) { backStackEntry ->
            val encoded = backStackEntry.arguments?.getString("albumName") ?: ""
            val albumName = java.net.URLDecoder.decode(encoded, "UTF-8")
            val filterPlaylistId = backStackEntry.arguments?.getInt("playlistId")?.takeIf { it != -1 }
            AlbumDetailScreen(
                albumName = albumName,
                filterPlaylistId = filterPlaylistId,
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onOpenQueue = onOpenQueue,
                onViewArtist = { artistName ->
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
                onEditMetadata = {
                    navController.navigate(Screen.AlbumEdit.createRoute(albumName))
                },
                onAlbumRenamed = { newName ->
                    // Replace this entry with the renamed album, so the back
                    // stack no longer holds the stale name.
                    navController.navigate(Screen.AlbumDetail.createRoute(newName)) {
                        popUpTo(Screen.AlbumDetail.route) { inclusive = true }
                    }
                },
            )
        }

        composable(
            route = Screen.AlbumEdit.route,
            arguments = listOf(navArgument("albumName") { type = NavType.StringType }),
        ) { backStackEntry ->
            val encoded = backStackEntry.arguments?.getString("albumName") ?: ""
            val albumName = java.net.URLDecoder.decode(encoded, "UTF-8")
            AlbumEditScreen(
                albumName = albumName,
                onBack = { navController.popBackStack() },
                onEditTrack = { trackId ->
                    navController.navigate(Screen.TrackEdit.createRoute(trackId))
                },
                onAlbumRenamed = { newName ->
                    // Replace this editor with one for the renamed album, so the
                    // back stack and the route both point at the album as saved.
                    navController.navigate(Screen.AlbumEdit.createRoute(newName)) {
                        popUpTo(Screen.AlbumEdit.route) { inclusive = true }
                    }
                },
            )
        }

        composable(
            route = Screen.TrackEdit.route,
            arguments = listOf(navArgument("trackId") { type = NavType.IntType }),
        ) { backStackEntry ->
            val trackId = backStackEntry.arguments?.getInt("trackId") ?: -1
            TrackEditScreen(
                trackId = trackId,
                onBack = { navController.popBackStack() },
                onEditAlbum = { albumName ->
                    navController.navigate(Screen.AlbumEdit.createRoute(albumName))
                },
            )
        }

        composable(
            route = Screen.Artist.route,
            arguments = listOf(navArgument("artistName") { type = NavType.StringType }),
        ) { backStackEntry ->
            ArtistScreen(
                artistName = backStackEntry.arguments?.getString("artistName").orEmpty(),
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onBack = { navController.popBackStack() },
                onAlbumClick = { albumName ->
                    navController.navigate(Screen.AlbumDetail.createRoute(albumName))
                },
                onViewArtist = { artistName ->
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
            )
        }

        composable(
            route = Screen.Player.route,
        ) {
            PlayerScreen(
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onBack = { navController.popBackStack() },
                onOpenQueue = onOpenQueue,
                onViewArtist = { artistName ->
                    navController.popBackStack()
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
                onViewAlbum = { albumName ->
                    navController.popBackStack()
                    navController.navigate(Screen.AlbumDetail.createRoute(albumName))
                },
            )
        }

        composable(
            route = Screen.Queue.route,
        ) {
            nl.muorg.android.ui.screen.queue.QueueScreen(
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onBack = { navController.popBackStack() },
                onViewArtist = { artistName ->
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
                onViewAlbum = { albumName ->
                    navController.navigate(Screen.AlbumDetail.createRoute(albumName))
                },
            )
        }

        composable(Screen.Playlists.route) {
            PlaylistsScreen(
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onPlaylistClick = { playlistId ->
                    navController.navigate(Screen.PlaylistAlbums.createRoute(playlistId))
                },
                onOpenQueue = onOpenQueue,
            )
        }

        composable(
            route = Screen.PlaylistAlbums.route,
            arguments = listOf(navArgument("playlistId") { type = NavType.IntType }),
        ) { backStackEntry ->
            val currentPlaylistId = backStackEntry.arguments?.getInt("playlistId") ?: -1
            PlaylistAlbumsScreen(
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onAlbumClick = { albumName ->
                    navController.navigate(Screen.AlbumDetail.createRoute(albumName, currentPlaylistId.takeIf { it != -1 }))
                },
                onBack = { navController.popBackStack() },
                onOpenQueue = onOpenQueue,
                onViewArtist = { artistName ->
                    navController.navigate(Screen.Artist.createRoute(artistName))
                },
            )
        }

        composable(
            route = Screen.Settings.route,
            arguments = listOf(
                navArgument("section") { type = NavType.StringType; nullable = true; defaultValue = null },
            ),
        ) { backStackEntry ->
            SettingsScreen(
                initialSection = backStackEntry.arguments?.getString("section"),
                onLoggedOut = {
                    navController.navigate(Screen.Welcome.route) {
                        popUpTo(0) { inclusive = true }
                    }
                },
                onSwitchConfigured = { navController.navigate(Screen.Switching.route) },
                onOpenReports = { navController.navigate(Screen.Reports.route) },
                onOpenStats = { navController.navigate(Screen.Stats.route) },
                onOpenWrapped = { navController.navigate(Screen.Wrapped.route) },
            )
        }

        composable(Screen.Stats.route) {
            StatsScreen(
                onBack = { navController.popBackStack() },
            )
        }

        composable(Screen.Wrapped.route) {
            WrappedScreen(
                onBack = { navController.popBackStack() },
            )
        }

        composable(Screen.Reports.route) {
            ReportsScreen(
                onBack = { navController.popBackStack() },
                onOpenReport = { kind ->
                    navController.navigate(Screen.ReportDetail.createRoute(kind))
                },
            )
        }

        composable(
            route = Screen.ReportDetail.route,
            arguments = listOf(navArgument("kind") { type = NavType.StringType }),
        ) { backStackEntry ->
            ReportDetailScreen(
                kind = nl.muorg.android.util.LibraryReports.Kind
                    .fromRouteArg(backStackEntry.arguments?.getString("kind")),
                playerViewModel = playerViewModel,
                imageLoader = imageLoader,
                baseUrl = baseUrl,
                onBack = { navController.popBackStack() },
            )
        }
    }
}
