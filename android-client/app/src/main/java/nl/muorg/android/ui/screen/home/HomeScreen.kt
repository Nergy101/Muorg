package nl.muorg.android.ui.screen.home

import nl.muorg.android.util.Discography
import nl.muorg.android.ui.easteregg.TappableLogo
import nl.muorg.android.ui.component.OrcMunchingMeter
import nl.muorg.android.ui.component.EmptyState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil.ImageLoader
import coil.compose.AsyncImage
import nl.muorg.android.R
import nl.muorg.android.data.preferences.AppPreferences
import nl.muorg.android.data.repository.Mix
import nl.muorg.android.ui.screen.settings.ProfilesViewModel
import nl.muorg.android.ui.component.AlbumCard
import nl.muorg.android.ui.component.CoverMosaic
import nl.muorg.android.ui.component.LocalBottomInset
import nl.muorg.android.ui.component.MarqueeText
import nl.muorg.android.ui.component.coverModelFor
import androidx.compose.ui.graphics.RectangleShape
import nl.muorg.android.ui.glass.GlassMaterial
import nl.muorg.android.ui.glass.GlassSurface
import nl.muorg.android.ui.glass.scrimLabelStyle
import nl.muorg.android.ui.icon.MageIcon
import nl.muorg.android.ui.layout.rememberGridColumns
import nl.muorg.android.ui.player.PlayerViewModel
import nl.muorg.android.ui.theme.MuorgShapes

/** "Shuffle all" seeds the queue with this many random songs from the catalog. */
private const val SHUFFLE_ALL_COUNT = 100

/**
 * The web's Home tab (`HomeView.vue`): shelves, not a library. "Recommended"
 * is four albums re-rolled on demand; "Mixes" are eight ephemeral, genre-themed
 * playlists that live only for the session.
 */
@Composable
fun HomeScreen(
    playerViewModel: PlayerViewModel,
    imageLoader: ImageLoader,
    baseUrl: String,
    onOpenAlbum: (String) -> Unit,
    onOpenMix: (Int) -> Unit,
    onViewArtist: (String) -> Unit = {},
    modifier: Modifier = Modifier,
    viewModel: HomeViewModel = hiltViewModel(),
    // NER-326: the active listening profile, shown on Home once the server
    // has more than one profile.
    profilesViewModel: ProfilesViewModel = hiltViewModel(),
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val profilesState by profilesViewModel.uiState.collectAsStateWithLifecycle()
    val sections by viewModel.homeSections.collectAsStateWithLifecycle()
    // Customize mode is per-visit: reordering/hiding persists, the mode itself
    // does not.
    var customizing by rememberSaveable { mutableStateOf(false) }

    // Local mode's automatic first scan: while it runs, a full-screen loader
    // with the scanner bar replaces the page. It hides itself as soon as the
    // scan completes, revealing the filled shelves underneath.
    if (state.isScanning) {
        ScanningPlaceholder(
            progress = state.scanProgress,
            total = state.scanTotal,
            modifier = modifier
                .fillMaxSize()
                .background(MaterialTheme.colorScheme.background),
        )
        return
    }

    val columns = rememberGridColumns()
    LazyVerticalGrid(
        columns = GridCells.Fixed(columns),
        modifier = modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
        contentPadding = PaddingValues(
            start = 16.dp,
            end = 16.dp,
            bottom = LocalBottomInset.current + 16.dp,
        ),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item(span = { GridItemSpan(maxLineSpan) }) {
            HomeHeader(
                shuffleEnabled = !state.isOfflineMode,
                profileLabel = if (profilesState.enabled && profilesState.activeProfile != null) {
                    "Listening as ${profilesState.activeProfile!!.name}"
                } else {
                    null
                },
                customizing = customizing,
                onLogoTapped = viewModel::onLogoTapped,
                onToggleCustomize = { customizing = !customizing },
                onShuffleAll = {
                    playerViewModel.startShuffleAll(
                        viewModel.allTracks().shuffled().take(SHUFFLE_ALL_COUNT)
                    )
                },
            )
        }

        // The catalog finished loading and holds nothing: one friendly state
        // instead of four empty shelves.
        if (!state.loading && state.error == null && !state.isOfflineMode &&
            state.recommended.isEmpty() && state.mixes.isEmpty() &&
            state.mostPlayed.isEmpty() && state.recentlyPlayed.isEmpty()
        ) {
            item(span = { GridItemSpan(maxLineSpan) }) {
                EmptyState(
                    title = "Your library is empty",
                    body = if (state.isLocal) {
                        "Point Muorg at a folder with music (Settings → Music source), then rescan."
                    } else {
                        "Add music to your server and rescan to see it here."
                    },
                )
            }
        }

        // Offline mode is a hard divide: every shelf is a server call, so
        // instead of four empty sections the page says so once, in the middle.
        if (state.isOfflineMode) {
            item(span = { GridItemSpan(maxLineSpan) }) {
                OfflineModePlaceholder()
            }
            return@LazyVerticalGrid
        }

        // Shelves render in the order chosen in customize mode; hidden ones
        // drop out here and are listed at the bottom while customizing.
        sections.forEachIndexed { index, id ->
            when (id) {
                "recommended" -> {
                    item(span = { GridItemSpan(maxLineSpan) }) {
                        ShelfHeader(
                            icon = "heart",
                            title = "Recommended",
                            busy = "recommended" in state.refreshing,
                            onRefresh = viewModel::refreshRecommended,
                            customizing = customizing,
                            canMoveUp = index > 0,
                            canMoveDown = index < sections.lastIndex,
                            onMoveUp = { viewModel.moveSection(id, -1) },
                            onMoveDown = { viewModel.moveSection(id, 1) },
                            onHide = { viewModel.setSectionVisible(id, false) },
                            showDivider = index > 0,
                        )
                    }

                    if (state.error != null) {
                        item(span = { GridItemSpan(maxLineSpan) }) {
                            Text(
                                text = "Couldn't load recommended.",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.error,
                                modifier = Modifier.padding(vertical = 8.dp),
                            )
                        }
                    }

                    items(state.recommended, key = { it.albumName + it.artist }) { album ->
                        AlbumCard(
                            album = album,
                            baseUrl = baseUrl,
                            imageLoader = imageLoader,
                            onClick = { onOpenAlbum(album.albumName) },
                            onViewArtist = album.artist.takeIf { Discography.isLinkable(it) }?.let { name -> { onViewArtist(name) } },
                        )
                    }

                    if (state.loading && state.recommended.isEmpty()) {
                        items(4) { ShelfSkeletonCard() }
                    }
                }
                "mixes" -> {
                    item(span = { GridItemSpan(maxLineSpan) }) {
                        ShelfHeader(
                            icon = "color-swatch",
                            title = "Mixes",
                            busy = "mixes" in state.refreshing,
                            onRefresh = viewModel::refreshMixes,
                            customizing = customizing,
                            canMoveUp = index > 0,
                            canMoveDown = index < sections.lastIndex,
                            onMoveUp = { viewModel.moveSection(id, -1) },
                            onMoveDown = { viewModel.moveSection(id, 1) },
                            onHide = { viewModel.setSectionVisible(id, false) },
                            showDivider = index > 0,
                        )
                    }

                    items(state.mixes, key = { it.name }) { mix ->
                        MixCard(
                            mix = mix,
                            // Resolved once per lineup: local art files in local mode,
                            // server cover URLs otherwise.
                            covers = remember(mix.coverTrackIds, baseUrl) {
                                mix.coverTrackIds.map {
                                    coverModelFor(viewModel.trackFor(it)?.localCoverPath, it, baseUrl)
                                }
                            },
                            imageLoader = imageLoader,
                            onClick = { onOpenMix(mix.id) },
                        )
                    }

                    if (state.loading && state.mixes.isEmpty()) {
                        items(4) { ShelfSkeletonCard() }
                    }
                }
                "most" -> {
                    item(span = { GridItemSpan(maxLineSpan) }) {
                        ShelfHeader(
                            icon = "chart-up",
                            title = "Most Played",
                            busy = "most" in state.refreshing,
                            onRefresh = viewModel::refreshMostPlayed,
                            customizing = customizing,
                            canMoveUp = index > 0,
                            canMoveDown = index < sections.lastIndex,
                            onMoveUp = { viewModel.moveSection(id, -1) },
                            onMoveDown = { viewModel.moveSection(id, 1) },
                            onHide = { viewModel.setSectionVisible(id, false) },
                            showDivider = index > 0,
                        )
                    }

                    items(state.mostPlayed, key = { "top-" + it.albumName + it.artist }) { album ->
                        AlbumCard(
                            album = album,
                            baseUrl = baseUrl,
                            imageLoader = imageLoader,
                            onClick = { onOpenAlbum(album.albumName) },
                            onViewArtist = album.artist.takeIf { Discography.isLinkable(it) }?.let { name -> { onViewArtist(name) } },
                        )
                    }

                    if (state.loading && state.mostPlayed.isEmpty()) {
                        items(4) { ShelfSkeletonCard() }
                    }
                }
                "recent" -> {
                    item(span = { GridItemSpan(maxLineSpan) }) {
                        ShelfHeader(
                            icon = "clock",
                            title = "Recently Played",
                            busy = "recent" in state.refreshing,
                            onRefresh = viewModel::refreshRecentlyPlayed,
                            customizing = customizing,
                            canMoveUp = index > 0,
                            canMoveDown = index < sections.lastIndex,
                            onMoveUp = { viewModel.moveSection(id, -1) },
                            onMoveDown = { viewModel.moveSection(id, 1) },
                            onHide = { viewModel.setSectionVisible(id, false) },
                            showDivider = index > 0,
                        )
                    }

                    items(state.recentlyPlayed, key = { "recent-" + it.albumName + it.artist }) { album ->
                        AlbumCard(
                            album = album,
                            baseUrl = baseUrl,
                            imageLoader = imageLoader,
                            onClick = { onOpenAlbum(album.albumName) },
                            onViewArtist = album.artist.takeIf { Discography.isLinkable(it) }?.let { name -> { onViewArtist(name) } },
                        )
                    }

                    if (state.loading && state.recentlyPlayed.isEmpty()) {
                        items(4) { ShelfSkeletonCard() }
                    }
                }
            }
        }

        // While customizing, hidden shelves are listed so they can be shown
        // again, with a reset for the default order.
        if (customizing) {
            val hidden = AppPreferences.HOME_SECTION_IDS - sections.toSet()
            if (hidden.isNotEmpty()) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Column {
                        Spacer(Modifier.height(12.dp))
                        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.2f))
                        Text(
                            text = "Hidden sections",
                            style = MaterialTheme.typography.titleMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(top = 24.dp, bottom = 4.dp),
                        )
                    }
                }
                items(hidden, key = { it }) { id ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = SECTION_TITLES.getValue(id),
                            style = MaterialTheme.typography.bodyLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.weight(1f),
                        )
                        Box(
                            modifier = Modifier
                                .size(40.dp)
                                .clickable(
                                    interactionSource = remember { MutableInteractionSource() },
                                    indication = null,
                                    onClick = { viewModel.setSectionVisible(id, true) },
                                ),
                            contentAlignment = Alignment.Center,
                        ) {
                            MageIcon(
                                name = "eye",
                                tint = MaterialTheme.colorScheme.primary,
                                contentDescription = "Show ${SECTION_TITLES.getValue(id)}",
                                modifier = Modifier.size(18.dp),
                            )
                        }
                    }
                }
            }
            item(span = { GridItemSpan(maxLineSpan) }) {
                TextButton(onClick = viewModel::resetHomeSections) {
                    Text("Reset to default order")
                }
            }
        }
    }
}

/** Stand-in for [AlbumCard] while a shelf's first page is still loading. */
@Composable
private fun ShelfSkeletonCard(modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .fillMaxWidth()
            .aspectRatio(1f)
            .clip(MuorgShapes.card)
            .background(MaterialTheme.colorScheme.surfaceVariant),
    )
}

/**
 * The brand row: the Muorg mark and name on the left (as in the web's
 * sidebar), "Shuffle all" as a glass pill on the right. Always shown, even
 * in offline mode — there the button is dimmed and inert, since the catalog
 * is not loaded.
 */
@Composable
private fun HomeHeader(
    shuffleEnabled: Boolean,
    profileLabel: String?,
    customizing: Boolean,
    onToggleCustomize: () -> Unit,
    onShuffleAll: () -> Unit,
    onLogoTapped: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(top = 8.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // Image, not Icon: Icon tints to a single colour and flattens the mark
        // to a silhouette; the logo carries its own colours.
        TappableLogo(
            size = 30.dp,
            contentDescription = null,
            onTap = onLogoTapped,
        )
        Spacer(Modifier.width(8.dp))
        Text(
            text = "Muorg",
            style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
            color = MaterialTheme.colorScheme.onSurface,
        )
        Spacer(Modifier.weight(1f))
        Box(
            modifier = Modifier
                .size(36.dp)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onToggleCustomize,
                ),
            contentAlignment = Alignment.Center,
        ) {
            MageIcon(
                name = if (customizing) "check" else "pencil",
                tint = if (customizing) MaterialTheme.colorScheme.primary
                       else MaterialTheme.colorScheme.onSurfaceVariant,
                contentDescription = if (customizing) "Done customizing" else "Customize home",
                modifier = Modifier.size(18.dp),
            )
        }
        Spacer(Modifier.width(4.dp))
        if (profileLabel != null) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.padding(end = 8.dp),
            ) {
                MageIcon(
                    name = "user",
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(14.dp),
                )
                Spacer(Modifier.width(4.dp))
                Text(
                    text = profileLabel,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
        GlassSurface(
            material = GlassMaterial.Glass,
            shape = MuorgShapes.pill,
            modifier = Modifier
                .height(36.dp)
                .clickable(
                    enabled = shuffleEnabled,
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onShuffleAll,
                ),
        ) {
            Row(
                modifier = Modifier
                    .align(Alignment.Center)
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                MageIcon(
                    name = "exchange",
                    tint = if (shuffleEnabled) MaterialTheme.colorScheme.onSurface
                           else MaterialTheme.colorScheme.onSurfaceVariant,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    text = "Shuffle all",
                    style = MaterialTheme.typography.labelLarge,
                    color = if (shuffleEnabled) MaterialTheme.colorScheme.onSurface
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/**
 * Full-screen loader for the local library's automatic first scan: the
 * scanner bar with its live progress, in place of the still-empty page.
 */
@Composable
private fun ScanningPlaceholder(
    progress: Int,
    total: Int,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier.padding(horizontal = 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        OrcMunchingMeter(
            title = "Munching on metadata…",
            detail = if (total > 0) "$progress / $total files scanned" else "Counting files…",
            progress = { if (total > 0) progress.toFloat() / total else null },
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/** Shown in place of every shelf while offline mode is on. */
@Composable
private fun OfflineModePlaceholder() {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 96.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        MageIcon(
            name = "download",
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(40.dp),
        )
        Spacer(Modifier.height(12.dp))
        Text(
            text = "You are in offline mode",
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onSurface,
        )
        Spacer(Modifier.height(4.dp))
        Text(
            text = "Only downloaded music is available.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** Shelf id -> display title, for the customize-mode hidden list. */
private val SECTION_TITLES = mapOf(
    "recommended" to "Recommended",
    "mixes" to "Mixes",
    "most" to "Most Played",
    "recent" to "Recently Played",
)

/**
 * Shelf title with its Mage glyph and the circular refresh control on the
 * right. The bottom spacing belongs to the row, not the heading, so the button
 * centres on the heading's own centre line. In customize mode the refresh
 * control is swapped for move/hide controls.
 */
@Composable
private fun ShelfHeader(
    icon: String,
    title: String,
    busy: Boolean,
    onRefresh: () -> Unit,
    customizing: Boolean = false,
    canMoveUp: Boolean = false,
    canMoveDown: Boolean = false,
    onMoveUp: () -> Unit = {},
    onMoveDown: () -> Unit = {},
    onHide: () -> Unit = {},
    showDivider: Boolean = false,
) {
    val spin = rememberInfiniteTransition(label = "refreshSpin")
    val angle by spin.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart),
        label = "refreshAngle",
    )

    Column {
        if (showDivider) {
            Spacer(Modifier.height(12.dp))
            HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.2f))
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 24.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            MageIcon(
                name = icon,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(20.dp),
            )
            Spacer(Modifier.width(6.dp))
            Text(
                text = title,
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            if (customizing) {
                HeaderIconButton(
                    icon = "arrow-up",
                    contentDescription = "Move $title up",
                    enabled = canMoveUp,
                    onClick = onMoveUp,
                )
                HeaderIconButton(
                    icon = "arrow-down",
                    contentDescription = "Move $title down",
                    enabled = canMoveDown,
                    onClick = onMoveDown,
                )
                HeaderIconButton(
                    icon = "eye-off",
                    contentDescription = "Hide $title",
                    enabled = true,
                    onClick = onHide,
                )
            } else {
                Box(
                    modifier = Modifier
                        .size(48.dp)
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = onRefresh,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    GlassSurface(
                        material = GlassMaterial.Glass,
                        shape = MuorgShapes.pill,
                        modifier = Modifier.size(36.dp),
                    ) {
                        MageIcon(
                            name = "refresh",
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            contentDescription = "New $title",
                            modifier = Modifier
                                .align(Alignment.Center)
                                .size(16.dp)
                                .graphicsLayer { rotationZ = if (busy) angle else 0f },
                        )
                    }
                }
            }
        }
    }
}

/** Small circular header button used by customize mode. */
@Composable
private fun HeaderIconButton(
    icon: String,
    contentDescription: String,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val tint = if (enabled) MaterialTheme.colorScheme.onSurfaceVariant
               else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.35f)
    Box(
        modifier = Modifier
            .size(40.dp)
            .clickable(
                enabled = enabled,
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        MageIcon(
            name = icon,
            tint = tint,
            contentDescription = contentDescription,
            modifier = Modifier.size(18.dp),
        )
    }
}

/** A mix tile: a 2x2 cover mosaic under the same frosted caption as an album. */
@Composable
private fun MixCard(
    mix: Mix,
    covers: List<Any>,
    imageLoader: ImageLoader,
    onClick: () -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .shadow(
                elevation = 8.dp,
                shape = MuorgShapes.card,
                clip = false,
                ambientColor = Color.Black.copy(alpha = 0.30f),
                spotColor = Color.Black.copy(alpha = 0.30f),
            )
            .clip(MuorgShapes.card)
            .background(MaterialTheme.colorScheme.surface)
            .aspectRatio(1f)
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
            ),
    ) {
        CoverMosaic(
            covers = covers,
            imageLoader = imageLoader,
            modifier = Modifier.fillMaxSize(),
        ) {
            MageIcon(
                name = "color-swatch",
                tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.4f),
                modifier = Modifier.align(Alignment.Center).size(40.dp),
            )
        }

        GlassSurface(
            material = GlassMaterial.Scrim,
            shape = RectangleShape,
            modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth(),
        ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 10.dp, end = 8.dp, top = 14.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            MarqueeText(
                text = mix.name,
                style = scrimLabelStyle(MaterialTheme.typography.titleSmall),
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(6.dp))
            MageIcon(
                name = "music",
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(12.dp),
            )
            Spacer(Modifier.width(3.dp))
            Text(
                text = "${mix.trackIds.size}",
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        }
    }
}

/** One cover fills the square; four tile it. Matches `MixCard.vue`. */
