<template>
  <!-- Fixed to the viewport (not just the content column) so the blurred
       backdrop runs full-screen behind the floating frosted sidebar at lg,
       in art-fullscreen mode and in the normal player alike. -->
  <div
    v-if="player.currentTrack"
    class="fixed inset-0 z-30 flex flex-col overflow-hidden pt-[env(safe-area-inset-top)]"
    :class="{ 'controls-on-light': lightBackdrop }"
    :style="rootStyle"
    @pointerdown="onPlayerPointerdown"
  >
    <!-- Dominant-colour backdrop (shared with the album view). In art-fullscreen
         mode the blurred art becomes the sharp full-bleed background. -->
    <CoverBackdrop :cover-url="coverUrl" :sharp="artFullscreen" />

    <!-- Art-fullscreen: the top bar is hidden, so the queue gets a collapsed
         menu in the top right — the same expand pattern as the Muorg nav rail.
         Expanded, it drops a glass panel listing the current queue. -->
    <div v-if="artFullscreen" class="absolute right-3 top-3 z-20 flex flex-col items-end">
      <button
        type="button"
        class="glass flex h-10 items-center gap-1.5 rounded-full px-3.5 text-white/75 transition-colors hover:bg-white/10 hover:text-white"
        aria-label="Queue"
        :aria-expanded="queueMenuOpen"
        @click="queueMenuOpen = !queueMenuOpen"
      >
        <MageIcon name="stack" class="h-5 w-5" />
        <span class="text-label-lg">Queue</span>
      </button>
      <div
        v-if="queueMenuOpen"
        class="glass fs-queue-menu mt-2 flex max-h-[50vh] w-[min(320px,calc(100vw-24px))] flex-col overflow-hidden rounded-2xl"
      >
        <QueueMiniList />
      </div>
    </div>

    <!-- The glow backdrop above still spans the full shell; only the controls
         column is centred, so seek and transport stay near the art on desktop
         instead of stretching to the edges. Uncapped below md — and uncapped
         in art-fullscreen mode, where the bottom bar spans the whole screen
         width. -->
    <!-- @container: the side queue panel below keys off this column's actual
         width ("show it as long as it fits"), not the viewport breakpoint. -->
    <div
      class="@container relative z-10 flex min-h-0 w-full flex-1 flex-col md:mx-auto"
      :class="artFullscreen ? 'md:max-w-none lg:max-w-none' : 'md:max-w-[640px] lg:max-w-5xl'"
    >
      <!-- Top row. The back chevron is centred in the middle of the row at
           every size (the chrome pill is hidden at lg, so left-aligned would
           look orphaned). Hidden entirely in art-fullscreen mode, which keeps
           only the bottom bar. The player root is fixed to the viewport, so
           when the nav is collapsed into a top bar (m-4 + h-14 = 72px tall)
           the row must drop by that much at lg, or the chevron hides behind
           the top-nav. -->
      <div
        v-if="!artFullscreen"
        class="relative flex h-14 shrink-0 items-center px-2"
        :class="sidebarCollapsed ? 'lg:mt-[72px]' : ''"
      >
        <button
          type="button"
          class="absolute left-1/2 flex h-10 w-10 -translate-x-1/2 items-center justify-center rounded-full text-white/75"
          aria-label="Back"
          @click="router.back()"
        >
          <MageIcon name="chevron-down" class="h-6 w-6" />
        </button>
        <div class="flex-1" />
        <!-- Mobile: the chrome pill lives in the top bar. On desktop (lg) it
             moves underneath the transport buttons — see below. -->
        <div class="flex items-center overflow-hidden rounded-full lg:hidden">
          <button
            v-if="settings.sleepTimerEnabled"
            type="button"
            class="flex h-10 items-center gap-1.5 px-1 text-white transition-colors hover:bg-white/10"
            aria-label="Sleep timer"
            @click="onSleepButton"
          >
            <MageIcon name="moon" class="h-5 w-5" />
            <span
              v-if="player.sleepTimerActive"
              class="pr-1.5 text-label-md tabular-nums"
            >{{ sleepLabel }}</span>
          </button>
          <button
            v-if="hasLyrics"
            type="button"
            class="flex h-10 w-10 items-center justify-center text-white transition-colors hover:bg-white/10"
            :aria-label="showLyrics ? 'Show cover art' : 'Show lyrics'"
            @click="showLyrics = !showLyrics"
          >
            <MageIcon name="note-text" class="h-5 w-5" />
          </button>
        </div>
      </div>

      <!-- Stacked at every size: art centred on top, glass controls panel
           below it. On desktop the panel keeps a comfortable measure instead
           of stretching across the wide shell. -->
      <div
        class="relative flex min-h-0 flex-1 flex-col lg:gap-8 lg:px-10"
        :class="artFullscreen ? '' : 'lg:pb-6'"
      >
        <!-- Centre: cover only. `max-h-full` keeps the square from overflowing a
             short viewport; object-cover absorbs the crop if it ever clamps. -->
        <!-- Lyrics pane (replaces cover art when toggled on). In flow at every
             size so it only ever occupies the space above the controls panel. -->
        <div
          v-if="showLyrics && hasLyrics"
          class="flex min-h-0 flex-1 items-center justify-center px-6 lg:px-0 lg:pointer-events-none"
        >
          <div class="max-h-full w-full overflow-y-auto py-4 text-center lg:pointer-events-auto">
            <p v-if="sourceLabel" class="pb-2 text-label-sm text-white/45">
              via
              <a
                v-if="lyrics?.source === 'lastwave'"
                href="https://clashgram.org/"
                target="_blank"
                rel="noopener noreferrer"
                class="underline decoration-white/30 underline-offset-2"
                @click.stop
              >{{ sourceLabel }}</a>
              <template v-else>{{ sourceLabel }}</template>
            </p>
            <template v-if="isSynced">
              <p
                v-for="(l, i) in lrcLines"
                :key="i"
                ref="lyricLineEls"
                class="py-1.5 transition-all duration-200"
                :class="
                  i === activeLyricIndex
                    ? 'text-lg font-semibold text-white'
                    : 'text-white/45'
                "
              >{{ l.text }}</p>
            </template>
            <p
              v-else
              class="whitespace-pre-line px-4 text-body-md leading-relaxed text-white/75"
            >{{ lyrics?.lyrics }}</p>
          </div>
        </div>

        <div
          v-else
          class="flex min-h-0 flex-1 items-center justify-center px-6 lg:px-0 lg:pointer-events-none"
          @click="onCoverAreaClick"
        >
          <!-- 60vh cap: on a wide shell 86% would be taller than the centre column,
               so the art would clamp to a cropped rectangle. Never binds on phones.
               The pane stays in flow at every size, so `max-h-full` clamps the art
               to the space above the controls panel — on short desktop viewports
               the cover can no longer slide behind the glass controls. At lg the
               NORMAL player's art is height-driven instead: it fills the centre
               pane (capped at 520px) so a wide shell no longer leaves dead space
               beside the art. In art-fullscreen mode the art keeps the vh-capped
               sizing: height-driven there would push the cover up behind the
               floating top nav instead of centring it with even space around. -->
          <div
            class="relative flex max-h-full w-[86%] max-w-[60vh] items-center justify-center transition-all duration-300 lg:pointer-events-auto lg:cursor-pointer"
            :class="artFullscreen
              ? (player.fsShowCover ? '' : 'scale-90 opacity-0')
              : 'lg:h-full lg:max-h-[520px] lg:w-auto lg:max-w-none lg:aspect-square'"
            role="button"
            aria-label="Cycle player display"
            @click.stop="onCoverClick"
          >
            <div
              class="absolute inset-0 rounded-full"
              :style="{ background: `radial-gradient(circle, rgba(${glowRgb},0.45) 0%, transparent 70%)`, filter: 'blur(32px)' }"
              aria-hidden="true"
            />
            <div
              class="relative aspect-square max-h-full w-full overflow-hidden shadow-2xl"
              :class="settings.squarePlayerCover ? '' : 'rounded-2xl'"
            >
              <img
                v-if="coverUrl"
                :src="coverUrl"
                :alt="player.currentTrack.album ?? ''"
                class="h-full w-full object-cover"
              />
              <div v-else class="flex h-full w-full items-center justify-center bg-black/30">
                <MageIcon name="music" class="h-10 w-10 text-white/50" />
              </div>
            </div>
          </div>
        </div>

        <!-- Info + controls on one glass backpanel below the cover. On desktop
             the panel keeps a centred measure rather than full width. -->
        <div
          class="controls-panel relative z-10 flex shrink-0 glass"
          :class="artFullscreen
            ? 'controls-panel-fs m-0 mt-auto w-full flex-row items-center gap-4 rounded-b-none rounded-t-3xl py-3 pl-6 pr-3 lg:px-6'
            : 'm-2 flex-col rounded-3xl p-2 lg:m-0 lg:mx-auto lg:mt-auto lg:w-full lg:max-w-[480px] lg:gap-1 lg:px-4 lg:py-2' + (queuePanelOpen ? ' @min-[820px]:max-w-[820px] @min-[820px]:pr-[316px]' : '')"
        >
          <!-- Track info bottom-left, quick actions opposite, both above the seek bar.
               In art-fullscreen mode the panel is a single bottom row: cover +
               titles on the left, seek bar in the middle. On mobile the title
               takes the full top row and the action buttons share the second
               row with the artist/album line. -->
          <div
            class="flex shrink-0 min-w-0"
            :class="artFullscreen
              ? 'flex-1 flex-nowrap items-center gap-3 px-0 pb-0'
              : 'flex-wrap items-end gap-x-3 gap-y-2 px-6 pb-3 lg:gap-3 lg:px-0 lg:pb-0'"
          >
            <!-- In fullscreen-art mode the big cover is hidden, so a small art
                 square sits left of the title to keep the track identifiable;
                 tapping it exits fullscreen (mirrors tapping the big cover). -->
            <img
              v-if="artFullscreen && coverUrl"
              :src="coverUrl"
              :alt="player.currentTrack.album ?? ''"
              class="h-12 w-12 shrink-0 cursor-pointer rounded-lg object-cover shadow"
              role="button"
              aria-label="Show album cover"
              @click="toggleArtFullscreen"
            />
            <!-- This wrapper dissolves (contents) so the title and the
                 artist/album line join the outer wrapping row: title takes the
                 full top row, artist/album share the second row with the
                 action buttons. In fs mode it stacks as one column instead. -->
            <div
              class="min-w-0 flex-1"
              :class="artFullscreen ? 'flex flex-col' : 'contents'"
            >
              <div
                class="flex min-w-0 basis-full items-center gap-2"
                :class="artFullscreen ? '' : 'text-center'"
              >
                <!-- Format tag sits inline at the left edge of the title row,
                     left-aligned with the track title (desktop-width only;
                     in art-fullscreen the tag moves next to the favourite). -->
                <AudioFormatTag
                  v-if="!artFullscreen"
                  class="hidden h-7 shrink-0 text-white/55 hover:bg-white/10 hover:text-white @min-[820px]:flex"
                />
                <MarqueeText
                  :text="player.currentTrack.title ?? '—'"
                  class="min-w-0 flex-1 text-title-lg text-white lg:text-headline-sm"
                  :class="artFullscreen ? 'lg:text-title-md' : ''"
                />
              </div>
              <div class="min-w-0 flex-1">
                <p class="flex min-w-0 items-center gap-1.5 text-body-md text-white/75">
                  <MageIcon name="user" class="h-4 w-4 shrink-0" />
                  <span class="truncate"><ArtistLink :name="player.currentTrack.artist ?? player.currentTrack.album_artist" /></span><template v-if="artFullscreen && player.currentTrack.album"><MageIcon name="compact-disk" class="h-4 w-4 shrink-0" /><span class="truncate"><AlbumLink :name="player.currentTrack.album" :album-key="currentAlbumKey" /></span></template>
                </p>
                <p v-if="!artFullscreen" class="flex min-w-0 items-center gap-1.5 text-body-md text-white/75">
                  <MageIcon name="compact-disk" class="h-4 w-4 shrink-0" />
                  <span class="truncate"><AlbumLink :name="player.currentTrack.album" :album-key="currentAlbumKey" /></span>
                </p>
              </div>
            </div>
            <!-- Favorite sits right of the track title (non-fs; in fs it moves
                 next to the progress ring at the right end of the bottom row) -->
            <button
              v-if="!artFullscreen"
              type="button"
              class="chrome-glass flex h-8 w-8 shrink-0 items-center justify-center rounded-full transition-colors hover:bg-white/10"
              :class="[isFavorite ? 'text-white' : 'text-white/75 hover:text-white', heartPulse ? 'heart-pop' : '']"
              :aria-label="isFavorite ? 'Remove from favorites' : 'Add to favorites'"
              @click="onToggleFavorite"
              @animationend="heartPulse = false"
            >
              <!-- CSS `fill` beats the presentation attribute feather emits, so the
                   heart reads as solid once favourited. -->
              <MageIcon name="heart" class="h-5 w-5" :class="isFavorite ? 'fill-current' : ''" />
            </button>
            <div v-if="!artFullscreen" class="flex shrink-0 items-center gap-1">
              <button
                type="button"
                class="flex h-8 w-8 items-center justify-center rounded-full text-white/75 transition-colors hover:bg-white/10 hover:text-white"
                aria-label="Add to playlist"
                @click="openAddToPlaylist"
              >
                <MageIcon name="playlist-add" class="h-5 w-5" />
              </button>
              <button
                type="button"
                class="flex h-8 w-8 items-center justify-center rounded-full text-white/75 transition-colors hover:bg-white/10 hover:text-white"
                aria-label="Queue"
                @click="router.push({ name: 'player-queue' })"
              >
                <MageIcon name="stack" class="h-5 w-5" />
              </button>
              <!-- 3-dots, left of the fullscreen toggle (non-fs view) -->
              <button
                type="button"
                class="flex h-8 w-8 items-center justify-center rounded-full text-white/75 transition-colors hover:bg-white/10 hover:text-white"
                aria-label="Track actions"
                @click="openTrackActions"
              >
                <MageIcon name="dots" class="h-5 w-5" />
              </button>
              <!-- Fullscreen toggle, right of add-to-playlist (non-fs view) -->
              <button
                type="button"
                class="hidden h-8 w-8 items-center justify-center rounded-full transition-colors hover:bg-white/10 lg:flex"
                :class="'text-white/75 hover:text-white'"
                aria-label="Fullscreen artwork"
                @click="onCoverClick"
              >
                <MageIcon name="maximize" class="h-5 w-5" />
              </button>
              <!-- Popout (PiP) mini player, right of the fullscreen toggle.
                   Hidden in an installed PWA: no browser chrome there. -->
              <button
                v-if="popoutSupported && !isPwa"
                type="button"
                class="flex h-8 w-8 items-center justify-center rounded-full transition-colors hover:bg-white/10"
                :class="'text-white/75 hover:text-white'"
                :aria-label="pipActive ? 'Close popout player' : 'Pop out player'"
                @click="void togglePopout()"
              >
                <MageIcon name="arrow-up-right" class="h-5 w-5" />
              </button>
            </div>
          </div>

          <!-- Seek row (in fullscreen it shares the single bottom row). On
               desktop non-fs the volume slider sits right of the progress bar. -->
          <div
            class="shrink-0"
            :class="artFullscreen ? 'flex-none px-0' : 'px-6 lg:px-0'"
          >
            <div class="lg:flex lg:items-center lg:gap-4">
              <!-- In fs mode the linear bar is replaced by the circular ring
                   at the right end of the bottom row (next to maximize). -->
              <div
                v-if="!artFullscreen"
                ref="seekTrack"
                data-no-dismiss
                class="relative h-4 flex flex-1 items-center"
                @pointerdown="onSeekPointerdown"
              >
                <div class="h-1 w-full rounded-full bg-white/25">
                  <div
                    class="h-full rounded-full bg-white"
                    :style="{ width: `${displayedFraction * 100}%` }"
                  />
                </div>
                <div
                  class="absolute h-3.5 w-3.5 -translate-x-1/2 rounded-full bg-white shadow"
                  :style="{ left: `${displayedFraction * 100}%` }"
                />
              </div>
            </div>
            <div v-if="!artFullscreen" class="flex items-center justify-between pt-1">
              <span class="text-label-md tabular-nums text-white/55">{{ formatDuration(displayedSecs) }}</span>
              <span class="text-label-md tabular-nums text-white/55">
                -{{ formatDuration(Math.max(0, player.durationSecs - displayedSecs)) }}
              </span>
            </div>
          </div>

          <!-- Transport row (hidden in art-fullscreen mode). The tight gap and
               flush padding apply at every viewport, not just desktop; only
               the safe-area inset pads the bottom on phones, so the row sits
               as close to the bottom edge as the home indicator allows. -->
          <div
            v-if="!artFullscreen"
            class="flex shrink-0 items-center justify-center gap-2 px-0 pt-1 pb-[env(safe-area-inset-bottom)] lg:pt-0 lg:pb-0"
          >
            <button
              type="button"
              class="relative flex h-8 w-8 items-center justify-center transition-colors hover:text-white"
              :class="player.shuffleEnabled ? 'text-white' : 'text-white/75 hover:text-white'"
              :aria-pressed="player.shuffleEnabled"
              aria-label="Shuffle"
              @click="player.toggleShuffle()"
            >
              <MageIcon name="exchange" class="h-6 w-6" />
              <span
                v-if="player.shuffleEnabled"
                class="absolute bottom-0.5 h-1 w-1 rounded-full bg-white"
                aria-hidden="true"
              />
            </button>
            <button
              type="button"
              class="flex h-10 w-10 items-center justify-center text-white transition-transform hover:scale-110"
              aria-label="Previous track"
              @click="player.skipPrevious()"
            >
              <MageIcon name="previous" class="h-7 w-7" />
            </button>
            <button
              type="button"
              class="chrome-glass flex h-14 w-14 items-center justify-center rounded-full text-white transition-transform hover:scale-105"
              :aria-label="transportPlaying ? 'Pause' : 'Play'"
              @click="togglePlay"
            >
              <MageIcon :name="transportPlaying ? 'pause' : 'play'" class="h-8 w-8" />
            </button>
            <button
              type="button"
              class="flex h-10 w-10 items-center justify-center text-white transition-transform hover:scale-110"
              aria-label="Next track"
              @click="player.skipNext()"
            >
              <MageIcon name="next" class="h-7 w-7" />
            </button>
            <button
              type="button"
              class="relative flex h-8 w-8 items-center justify-center transition-colors hover:text-white"
              :class="player.repeatMode !== 'off' ? 'text-white' : 'text-white/75 hover:text-white'"
              :aria-pressed="player.repeatMode !== 'off'"
              aria-label="Repeat mode"
              @click="player.cycleRepeatMode()"
            >
              <MageIcon name="reload" class="h-6 w-6" />
              <span
                v-if="player.repeatMode === 'one'"
                class="absolute bottom-0.5 right-0.5 text-label-sm font-bold leading-none"
              >1</span>
              <span
                v-else-if="player.repeatMode === 'all'"
                class="absolute bottom-0.5 h-1 w-1 rounded-full bg-white"
                aria-hidden="true"
              />
            </button>
          </div>

          <!-- Volume: desktop (lg) only, paired with the chrome pill (sleep
               timer / lyrics / actions) in one row underneath the transport
               buttons. Mobile uses the hardware volume keys. In art-fullscreen
               mode only the volume pill remains. -->
          <div
            class="shrink-0 items-center justify-center gap-2 lg:gap-2"
            :class="artFullscreen ? 'flex justify-end pt-0' : 'hidden pt-2 lg:flex lg:pt-0'"
          >
            <!-- Quick actions (queue / add to playlist) live in the info row
                 above, next to the favourite button — no separate pill here.
                 The middle-cover toggle is gone too: pressing the album art
                 itself cycles the display variants. -->
            <!-- Format tag, left of the favourite (fs view only, desktop
                 viewports only — the bottom bar is too tight on phones) -->
            <AudioFormatTag
              v-if="artFullscreen"
              class="hidden h-8 shrink-0 text-white/75 hover:bg-white/10 hover:text-white lg:flex"
            />
            <!-- Favorite, just left of the progress ring (fs view only) -->
            <button
              v-if="artFullscreen"
              type="button"
              class="chrome-glass flex h-8 w-8 shrink-0 items-center justify-center rounded-full transition-colors hover:bg-white/10 lg:h-10 lg:w-10"
              :class="[isFavorite ? 'text-white' : 'text-white/75 hover:text-white', heartPulse ? 'heart-pop' : '']"
              :aria-label="isFavorite ? 'Remove from favorites' : 'Add to favorites'"
              @click="onToggleFavorite"
              @animationend="heartPulse = false"
            >
              <MageIcon name="heart" class="h-5 w-5 lg:h-6 lg:w-6" :class="isFavorite ? 'fill-current' : ''" />
            </button>
            <!-- Circular progress ring with a play/pause button inside (fs view
                 only), left of the maximize icon. Pressing the ring or the icon
                 toggles playback. The ring uses currentColor, so it follows the
                 text color (white normally, black in controls-on-light). -->
            <button
              v-if="artFullscreen"
              type="button"
              class="relative flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-white/75 transition-colors hover:bg-white/10 hover:text-white lg:h-10 lg:w-10"
              :aria-label="transportPlaying ? 'Pause' : 'Play'"
              @click="togglePlay"
            >
              <svg viewBox="0 0 20 20" class="absolute inset-0 h-full w-full -rotate-90" aria-hidden="true">
                <circle cx="10" cy="10" r="8" fill="none" class="text-white" stroke="currentColor" stroke-opacity="0.25" stroke-width="2.5" />
                <circle
                  cx="10" cy="10" r="8" fill="none" class="text-white" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"
                  :stroke-dasharray="PROGRESS_RING_C" :stroke-dashoffset="PROGRESS_RING_C * (1 - displayedFraction)"
                />
              </svg>
              <MageIcon :name="transportPlaying ? 'pause' : 'play'" class="h-3 w-3 lg:h-4 lg:w-4" />
            </button>
            <!-- Next track, just right of the progress ring (fs view only) -->
            <button
              v-if="artFullscreen"
              type="button"
              class="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-white/75 transition-colors hover:bg-white/10 hover:text-white lg:h-10 lg:w-10"
              aria-label="Next track"
              @click="player.skipNext()"
            >
              <MageIcon name="next" class="h-5 w-5 lg:h-6 lg:w-6" />
            </button>
            <!-- Fullscreen toggle: at the end of this row in the fs view only
                 (in the non-fs view it sits right of add-to-playlist above) -->
            <button
              v-if="artFullscreen"
              type="button"
              class="hidden h-8 w-8 items-center justify-center rounded-full transition-colors hover:bg-white/10 lg:flex lg:h-10 lg:w-10"
              :class="'text-white/75 hover:text-white'"
              :aria-label="player.fsShowCover ? 'Hide album cover' : 'Exit fullscreen'"
              @click="onCoverClick"
            >
              <MageIcon name="maximize" class="h-5 w-5 lg:h-6 lg:w-6" />
            </button>
            <!-- 3-dots track menu, rightmost in the fs view -->
            <button
              v-if="artFullscreen"
              type="button"
              class="flex h-8 w-8 items-center justify-center rounded-full text-white/75 transition-colors hover:bg-white/10 hover:text-white lg:h-10 lg:w-10"
              aria-label="Track actions"
              @click="openTrackActions"
            >
              <MageIcon name="dots" class="h-5 w-5 lg:h-6 lg:w-6" />
            </button>
            <div v-if="!artFullscreen" class="chrome-glass flex items-center overflow-hidden rounded-full">
              <button
                v-if="settings.sleepTimerEnabled"
                type="button"
                class="flex h-10 items-center gap-1.5 px-1 text-white transition-colors hover:bg-white/10"
                aria-label="Sleep timer"
                @click="onSleepButton"
              >
                <MageIcon name="moon" class="h-5 w-5" />
                <span
                  v-if="player.sleepTimerActive"
                  class="pr-1.5 text-label-md tabular-nums"
                >{{ sleepLabel }}</span>
              </button>
              <button
                v-if="hasLyrics"
                type="button"
                class="flex h-10 w-10 items-center justify-center text-white transition-colors hover:bg-white/10"
                :aria-label="showLyrics ? 'Show cover art' : 'Show lyrics'"
                @click="showLyrics = !showLyrics"
              >
                <MageIcon name="note-text" class="h-5 w-5" />
              </button>
            </div>
          </div>

          <!-- Shown whenever the content column is at least 820px wide (the
               width the widened panel needs), not just at the xl viewport:
               the queue rides the glass panel's right edge. Absolutely
               positioned so it matches the panel's exact height and scrolls
               internally without ever stretching the panel; the panel's
               matching right padding keeps the controls clear of it. It adds
               NO material of its own — no fill, no backdrop blur — so the
               card's glass shows through it exactly like the rest of the
               card; only the hairline separator marks the split. Hidden in
               art-fullscreen, where the panel is a single bottom bar. -->
          <div
            v-if="!artFullscreen && queuePanelOpen"
            class="absolute inset-y-0 right-0 hidden w-[300px] flex-col overflow-hidden rounded-r-3xl border-l border-white/10 @min-[820px]:flex"
          >
            <QueueMiniList />
          </div>

          <!-- Queue tab in the panel's top-right corner: the stack glyph plus a
               chevron that expands the side queue (pointing right) and
               collapses it again (pointing left, landing where the queue
               header's track count used to sit). Desktop-width only, hidden
               in art-fullscreen where the panel is a bottom bar. -->
          <button
            v-if="!artFullscreen"
            type="button"
            class="chrome-glass absolute right-2 top-2 z-20 hidden h-7 items-center justify-center gap-1 rounded-full px-2 text-white/75 transition-all hover:bg-white/10 hover:text-white @min-[820px]:flex"
            :aria-label="queuePanelOpen ? 'Collapse queue panel' : 'Expand queue panel'"
            :aria-expanded="queuePanelOpen"
            @click="queuePanelOpen = !queuePanelOpen"
          >
            <MageIcon name="stack" class="h-3.5 w-3.5" />
            <MageIcon :name="queuePanelOpen ? 'chevron-left' : 'chevron-right'" class="h-4 w-4" />
          </button>
        </div>
      </div>
    </div>

    <BottomSheet :open="showSleepSheet" @close="showSleepSheet = false">
      <div class="px-6 pb-6">
        <h2 class="mb-4 text-title-md text-on-surface">Sleep timer</h2>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="mins in SLEEP_PRESETS"
            :key="mins"
            type="button"
            class="rounded-full bg-surface-variant px-4 py-2 text-label-lg text-on-surface"
            @click="startSleep(mins)"
          >{{ mins }}m</button>
        </div>
      </div>
    </BottomSheet>

    <ConfirmDialog
      :open="showSleepConfirm"
      title="Sleep timer"
      :message="sleepConfirmMessage"
      confirm-label="Turn off"
      cancel-label="Keep"
      @confirm="onSleepTurnOff"
      @cancel="showSleepConfirm = false"
    />

    <TrackActionsSheet
      :open="showActionsSheet"
      :initial-level="actionsInitialLevel"
      :track="player.currentTrack"
      @close="showActionsSheet = false"
      @view-artist="onViewArtist"
      @view-album="onViewAlbum"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, onUnmounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import MageIcon from "../components/MageIcon.vue";
import MarqueeText from "../components/MarqueeText.vue";
import ArtistLink from "../components/ArtistLink.vue";
import AlbumLink from "../components/AlbumLink.vue";
import BottomSheet from "../components/BottomSheet.vue";
import ConfirmDialog from "../components/ConfirmDialog.vue";
import TrackActionsSheet from "../components/TrackActionsSheet.vue";
import { getTrackLyrics } from "../api/catalog";
import {
  currentOnlineStatus,
  resolveTrackLyrics,
  subscribeOnlineStatus,
  type ResolvedTrackLyrics,
} from "@shared/lyricsProviders";
import CoverBackdrop from "../components/CoverBackdrop.vue";
import QueueMiniList from "../components/QueueMiniList.vue";
import { rawMainColor, relativeLuminance, useDominantColor, useMostCommonColor } from "../composables/useDominantColor";
import { usePopoutPlayer } from "../composables/usePopoutPlayer";
import { useIsPwa } from "../composables/useIsPwa";
import { useSwipeDown } from "../composables/useSwipeDown";
import { sidebarCollapsed } from "../composables/sidebarCollapsed";
import { usePlayerStore } from "../stores/player";
import { useSettingsStore } from "../stores/settings";
import { formatDuration, useLibraryStore } from "../stores/library";
import { activeLrcIndex, parseLrc, type LrcLine } from "@shared/lyrics";
import { useCastStore } from "../stores/cast";
import AudioFormatTag from "../components/AudioFormatTag.vue";
import type { CatalogTrack } from "../types";

const SLEEP_PRESETS = [5, 10, 15, 20, 30, 45, 60, 90];

const router = useRouter();
const player = usePlayerStore();
const { pipActive, supported: popoutSupported, togglePopout } = usePopoutPlayer();
const isPwa = useIsPwa();
const settings = useSettingsStore();
const lib = useLibraryStore();
const currentAlbumKey = computed(() =>
  player.currentTrack ? lib.keyForTrack(player.currentTrack) : null,
);
const cast = useCastStore();

// ── Casting ────────────────────────────────────────────────────────────────
// While a session is live the server drives the audio, so the transport
// controls have to act on the device rather than the (now silent) local
// element — and the progress bar reads the device's reported position.

const transportPlaying = computed(() =>
  cast.isCasting ? cast.isPlaying : player.isPlaying,
);

function togglePlay(): void {
  if (!cast.isCasting) {
    player.playPause();
    return;
  }
  void (cast.isPlaying ? cast.pause() : cast.resume());
}

// The device reports where it actually is; fall back to the local clock
// between polls so the bar does not stutter.
const displayPositionSecs = computed(() =>
  cast.isCasting ? (cast.positionSecs ?? player.positionSecs) : player.positionSecs,
);

// --- Lyrics ---------------------------------------------------------------
// Embedded lyrics remain authoritative. When the opt-in setting is on and the
// browser is online, missing lyrics fall back through LRCLIB, LastWave, and
// lyrics.ovh. The request id prevents a slow response from a previous track
// (or an old setting) replacing the current track's lyrics.
const lyrics = ref<ResolvedTrackLyrics | null>(null);
const showLyrics = ref(false);
const lyricLineEls = ref<HTMLElement[]>([]);
const lrcLines = ref<LrcLine[]>([]);
const online = ref(currentOnlineStatus());
let lyricsRequest = 0;
let lyricsController: AbortController | undefined;
let unsubscribeOnline: (() => void) | undefined;

const hasLyrics = computed(() => lyrics.value != null);
const isSynced = computed(
  () => lyrics.value?.sync_format === "lrc" && lrcLines.value.length > 0,
);
const sourceLabel = computed(() => {
  switch (lyrics.value?.source) {
    case "lrclib": return "LRCLIB";
    case "lastwave": return "LastWave Lyrics";
    case "lyrics_ovh": return "lyrics.ovh";
    default: return "";
  }
});

const activeLyricIndex = computed(() =>
  isSynced.value ? activeLrcIndex(lrcLines.value, player.positionSecs) : -1,
);

watch(activeLyricIndex, (i) => {
  lyricLineEls.value[i]?.scrollIntoView({ block: "center", behavior: "smooth" });
});

async function loadLyrics(): Promise<void> {
  const requested = ++lyricsRequest;
  lyricsController?.abort();
  const controller = new AbortController();
  lyricsController = controller;
  const track = player.currentTrack;
  showLyrics.value = false;
  lrcLines.value = [];
  lyrics.value = null;
  if (!track) return;

  const result = await resolveTrackLyrics(track, {
    enabled: settings.onlineLyricsEnabled,
    online: online.value && !settings.offlineMode,
    getEmbedded: settings.offlineMode ? undefined : getTrackLyrics,
    signal: controller.signal,
  });
  if (requested !== lyricsRequest || player.currentTrack?.id !== track.id) return;
  lyrics.value = result;
  if (result?.sync_format === "lrc") lrcLines.value = parseLrc(result.lyrics);
}

watch(
  () => [
    player.currentTrack?.id,
    player.currentTrack?.title,
    player.currentTrack?.artist,
    player.currentTrack?.album,
    player.currentTrack?.duration_secs,
    settings.onlineLyricsEnabled,
    settings.offlineMode,
    online.value,
  ],
  () => { void loadLyrics(); },
  { immediate: true },
);

onMounted(() => {
  online.value = currentOnlineStatus();
  unsubscribeOnline = subscribeOnlineStatus((value) => { online.value = value; });
});

onBeforeUnmount(() => {
  lyricsRequest++;
  lyricsController?.abort();
  unsubscribeOnline?.();
});

onMounted(() => {
  if (!player.currentTrack) void router.replace({ name: "library" });
});

// Leaving the maximized view always drops art-fullscreen: the sidebar's
// collapsed state keys off it, and FS mode must not leak into the normal
// shell where it would keep the sidenav collapsed.
onUnmounted(() => {
  player.artFullscreen = false;
});

// --- Dominant-colour background lives in CoverBackdrop; glowRgb here only
// feeds the halo behind the cover art ---
const coverUrl = computed(() => player.currentCoverUrl);
const glowRgb = useDominantColor(coverUrl);
const modeRgb = useMostCommonColor(coverUrl);

/** True when the artwork behind the controls is light enough that white
 *  glyphs wash out over the sheer glass — the controls then switch to black
 *  (see the .controls-on-light rules below). Triggered when the album accent
 *  is pale OR the cover's overall (modal) color is light: a busy cover can
 *  have a mid-tone dominant color while its backdrop still reads light. */
const lightBackdrop = computed(
  () =>
    relativeLuminance(rawMainColor(glowRgb.value)) >= 0.45 ||
    relativeLuminance(modeRgb.value) >= 0.55,
);

// --- Art-fullscreen mode (desktop): clicking the cover hides it and unblurs
// the backdrop art into a sharp full-bleed background. The flag lives in the
// player store so the sidebar can collapse while this mode is on. ---
const artFullscreen = computed(() => player.artFullscreen);
function toggleArtFullscreen(): void {
  player.toggleArtFullscreen();
}

// Collapsed queue menu in the art-fullscreen top right; closed again when FS
// mode ends so it never leaks into the normal player.
const queueMenuOpen = ref(false);
watch(artFullscreen, (v) => {
  if (!v) queueMenuOpen.value = false;
});

// Side queue panel on the desktop maximized player: the chevron tab on the
// glass panel's right edge collapses and re-expands it.
const queuePanelOpen = ref(true);

/** Pressing the album art in the middle cycles through all three display
 *  variants: normal → FS with cover in the middle → FS with cover hidden
 *  (full-bleed backdrop) → back to normal. The cover stays clickable while
 *  hidden so the cycle can complete from the middle area. */
function onCoverClick(): void {
  // Deterministic 3-state cycle regardless of the persisted fsShowCover
  // (that value only decides the entry state via the maximize button):
  // normal → FS with cover → FS without cover → normal.
  if (!artFullscreen.value) {
    player.fsShowCover = true;
    player.toggleArtFullscreen();
  } else if (player.fsShowCover) {
    player.toggleFsShowCover();
  } else {
    player.toggleArtFullscreen();
  }
}

// Mobile art-fullscreen: tapping the backdrop (the hidden cover's area)
// exits fullscreen — the maximize button is desktop-only there.
function onCoverAreaClick(): void {
  if (artFullscreen.value && !window.matchMedia("(min-width: 1024px)").matches) {
    player.toggleArtFullscreen();
  }
}

// --- Swipe down to dismiss ---
// The sheet is a modal; the shell's edge-back gesture deliberately skips it,
// so the dismiss gesture lives here. The inline transform is only applied
// while a drag is in progress — a persistent one would override the
// modal-in/modal-out transition classes and kill the rise/fall animation.
const swipeDown = useSwipeDown({
  enabled: () => true,
  onCommit: () => router.back(),
});
const swipeProgress = swipeDown.progress;
const rootStyle = computed(() => ({
  ...(swipeProgress.value > 0
    ? { transform: `translateY(${Math.round(swipeProgress.value * 64)}px)` }
    : {}),
}));

function onPlayerPointerdown(e: PointerEvent): void {
  // The seek bar handles its own drags; don't arm a dismiss on top of them.
  if ((e.target as HTMLElement).closest("[data-no-dismiss]")) return;
  swipeDown.onPointerdown(e);
}

// --- Seek slider ---
const seekTrack = ref<HTMLElement | null>(null);
const seekPreview = ref<number | null>(null);
let seekPointerId: number | null = null;

/** Progress from whichever side is actually playing. */
const currentProgress = computed(() =>
  cast.isCasting && player.durationSecs > 0
    ? Math.min(1, displayPositionSecs.value / player.durationSecs)
    : player.progress,
);

const displayedFraction = computed(() => seekPreview.value ?? currentProgress.value);

/** Circumference of the fs-mode circular progress ring (svg r=8). */
const PROGRESS_RING_C = 2 * Math.PI * 8;
const displayedSecs = computed(() => displayedFraction.value * player.durationSecs);

function fractionFromEvent(e: PointerEvent): number {
  const el = seekTrack.value;
  if (!el) return 0;
  const rect = el.getBoundingClientRect();
  if (rect.width <= 0) return 0;
  return Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
}

function cleanupSeek(): void {
  seekPointerId = null;
  window.removeEventListener("pointermove", onSeekPointermove);
  window.removeEventListener("pointerup", onSeekPointerup);
  window.removeEventListener("pointercancel", onSeekPointerup);
}

function onSeekPointerdown(e: PointerEvent): void {
  seekPointerId = e.pointerId;
  seekPreview.value = fractionFromEvent(e);
  window.addEventListener("pointermove", onSeekPointermove);
  window.addEventListener("pointerup", onSeekPointerup);
  window.addEventListener("pointercancel", onSeekPointerup);
}

function onSeekPointermove(e: PointerEvent): void {
  if (e.pointerId !== seekPointerId) return;
  seekPreview.value = fractionFromEvent(e);
}

function onSeekPointerup(e: PointerEvent): void {
  if (e.pointerId !== seekPointerId) return;
  const fraction = seekPreview.value ?? currentProgress.value;
  const secs = fraction * player.durationSecs;
  cleanupSeek();
  // Hold the preview until the far side has moved, otherwise a FLAC seek
  // (which awaits a fresh stream token) or a cast seek (which awaits the next
  // status poll) flashes back to the old position.
  const seek = cast.isCasting ? cast.seek(secs) : player.seekTo(secs);
  void seek.finally(() => {
    seekPreview.value = null;
  });
}

// --- Sleep timer ---
const showSleepSheet = ref(false);
const showSleepConfirm = ref(false);

const sleepConfirmMessage = computed(
  () => `Playback will stop in ${formatDuration(Math.ceil(player.sleepTimerRemainingMs / 1000))}.`,
);

const sleepLabel = computed(() => {
  const total = Math.ceil(player.sleepTimerRemainingMs / 1000);
  return `${Math.floor(total / 60)}m ${total % 60}s`;
});

function onSleepButton(): void {
  if (player.sleepTimerActive) showSleepConfirm.value = true;
  else showSleepSheet.value = true;
}

function startSleep(mins: number): void {
  player.startSleepTimer(mins * 60_000);
  showSleepSheet.value = false;
}

function onSleepTurnOff(): void {
  player.cancelSleepTimer();
  showSleepConfirm.value = false;
}

// --- Track actions sheet ---
const showActionsSheet = ref(false);
/** The "+" jumps straight to the sheet's playlist picker. */
const actionsInitialLevel = ref<"main" | "playlists">("main");

function openTrackActions(): void {
  actionsInitialLevel.value = "main";
  showActionsSheet.value = true;
}

function openAddToPlaylist(): void {
  actionsInitialLevel.value = "playlists";
  showActionsSheet.value = true;
}

// --- Favourite ---
const isFavorite = computed(() =>
  player.currentTrack ? player.favorites.has(player.currentTrack.id) : false,
);

/** One-shot pop while the heart is being favourited (cleared by animationend). */
const heartPulse = ref(false);

function onToggleFavorite(): void {
  const t = player.currentTrack;
  if (!t) return;
  // Bounce only on favouriting, not on un-favouriting.
  if (!player.favorites.has(t.id)) heartPulse.value = true;
  // The store owns the optimistic flip and the revert on failure.
  void player.toggleFavorite(t);
}

function onViewArtist(): void {
  const t = player.currentTrack as CatalogTrack | null;
  if (!t) return;
  const name = t.artist ?? t.album_artist;
  if (name) void router.push({ name: "artist", params: { name } });
}

function onViewAlbum(): void {
  const t = player.currentTrack as CatalogTrack | null;
  if (!t) return;
  void router.push({ name: "album", params: { albumKey: lib.keyForTrack(t) } });
}
</script>

<style scoped>
/* The controls panel takes a dense fill of the playing album's accent hue at
   every viewport — the same treatment the desktop glass rules give the
   sidenav and mini player (the --glass-edge media query in style.css),
   applied here unconditionally so the maximized player matches on mobile
   too. The player store sets --glass-edge from the artwork; the white
   fallback applies when the art has no usable color. The controls on the
   panel stay white. The fill is mostly accent with a share of surface and no
   transparency, so the panel reads as solid accent-colored glass instead of
   a sheer wash over the blurred artwork. */
.controls-panel {
  background: color-mix(in srgb, rgb(var(--glass-edge, 255 255 255)) 45%, var(--surface) 55%);
  border-color: color-mix(in srgb, rgb(var(--glass-edge, 255 255 255)) 24%, transparent);
  box-shadow:
    0 10px 34px -8px rgba(0, 0, 0, 0.30),
    inset 0 1px 0 0 color-mix(in srgb, rgb(var(--glass-edge, 255 255 255)) 30%, transparent);
}

/* White text (dark artwork) gets the dense fill above; black text over
   light artwork (.controls-on-light) keeps a lighter, more accent-heavy fill
   so the panel stays light enough for the dark glyphs. */
.controls-on-light .controls-panel {
  background: color-mix(in srgb, rgb(var(--glass-edge, 255 255 255)) 45%, var(--surface) 40%, transparent 15%);
}

/* Art-fullscreen bottom bar: it sits on the sharp full-bleed artwork, so it
   stays a bit sheerer than the normal panel, but still carries a strong
   accent share. A stronger blur keeps the transport legible over the art. */
.controls-panel-fs {
  background: color-mix(in srgb, rgb(var(--glass-edge, 255 255 255)) 35%, var(--surface) 55%, transparent 10%);
  -webkit-backdrop-filter: blur(40px) saturate(200%);
  backdrop-filter: blur(40px) saturate(200%);
}

.controls-on-light .controls-panel-fs {
  background: color-mix(in srgb, rgb(var(--glass-edge, 255 255 255)) 35%, var(--surface) 35%, transparent 30%);
}

/* The FS queue dropdown floats over the sharp artwork too — sheer glass. */
.fs-queue-menu {
  background: color-mix(in srgb, var(--surface) 38%, transparent);
}

/* Light artwork behind the player: the sheer glass lets it show through, so
   white glyphs wash out. Every white text/fill in the player (including the
   queue panel's, via :deep) switches to black at the same alpha. */
.controls-on-light :deep(.text-white) { color: #000; }
.controls-on-light :deep(.text-white\/75) { color: rgb(0 0 0 / 0.75); }
.controls-on-light :deep(.text-white\/55) { color: rgb(0 0 0 / 0.55); }
.controls-on-light :deep(.text-white\/50) { color: rgb(0 0 0 / 0.5); }
.controls-on-light :deep(.text-white\/45) { color: rgb(0 0 0 / 0.45); }
.controls-on-light :deep(.text-white\/40) { color: rgb(0 0 0 / 0.4); }
.controls-on-light :deep(.bg-white) { background-color: #000; }
.controls-on-light :deep(.bg-white\/25) { background-color: rgb(0 0 0 / 0.25); }
.controls-on-light :deep(.bg-white\/10) { background-color: rgb(0 0 0 / 0.1); }
.controls-on-light :deep(.hover\:bg-white\/10:hover) { background-color: rgb(0 0 0 / 0.1); }
.controls-on-light :deep(.border-white\/10) { border-color: rgb(0 0 0 / 0.1); }

/* The controls column sits on the glass backpanel at every size, so the
   individual chrome pills (play, favourite, volume, actions) drop their own
   glass and stay flat — glass-on-glass just muddies the panel. */
.chrome-glass {
  background: transparent;
  border-color: transparent;
  box-shadow: none;
  -webkit-backdrop-filter: none;
  backdrop-filter: none;
}

/* No resting background discs on the round control buttons — only the hover
   state may paint. (:not(:hover) keeps this from beating the hover utility.) */
.controls-panel button:not(:hover) {
  background: transparent;
}
</style>
