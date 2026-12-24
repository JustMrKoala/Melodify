package com.justmrkoala.melodify.core

import android.app.PendingIntent
import android.content.Intent
import android.media.audiofx.Equalizer
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.CommandButton
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.justmrkoala.melodify.MainActivity
import com.justmrkoala.melodify.Melodify
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import java.io.File
import kotlin.math.abs

/** Gains in dB for 60 Hz, 230 Hz, 910 Hz, 3.6 kHz and 14 kHz, as on the desktop. */
val EQ_PRESETS = linkedMapOf(
    "Flat" to listOf(0f, 0f, 0f, 0f, 0f),
    "Bass boost" to listOf(6f, 3.5f, 0f, 0f, 0.5f),
    "Bass reducer" to listOf(-6f, -3f, 0f, 0f, 0f),
    "Vocal" to listOf(-2f, -1f, 3f, 3.5f, 1f),
    "Treble boost" to listOf(0f, 0f, 0.5f, 3.5f, 6f),
    "Loudness" to listOf(5f, 1.5f, -1f, 2f, 5f),
    "Acoustic" to listOf(3f, 1f, 1.5f, 2.5f, 2f),
    "Electronic" to listOf(4.5f, 2f, -1.5f, 2f, 4f),
    "Lo-fi" to listOf(2f, 1f, 0f, -4f, -8f),
)
private val EQ_FREQS = listOf(60, 230, 910, 3600, 14000)

/** When to stop: at a clock time (ms), or at the end of the song. */
data class Sleep(val at: Long = 0, val endOfSong: Boolean = false)
val sleepTimer = MutableStateFlow<Sleep?>(null)

fun Song.mediaItem(): MediaItem = MediaItem.Builder()
    .setMediaId(id)
    .setUri(Uri.fromFile(File(file)))
    .setMediaMetadata(
        MediaMetadata.Builder().setTitle(title).setArtist(artist).setAlbumTitle(album.ifEmpty { null })
            .setArtworkUri(art?.let { Uri.fromFile(File(it)) }).setIsPlayable(true).setIsBrowsable(false).build(),
    ).build()

/** Plays music in the background, with controls in the notification and on the lock screen. */
class PlayerService : MediaSessionService() {
    private val app get() = application as Melodify
    private val scope = MainScope()
    private lateinit var player: ExoPlayer
    private var session: MediaSession? = null
    private var eq: Equalizer? = null
    private val like = SessionCommand("like", Bundle.EMPTY)

    override fun onCreate() {
        super.onCreate()
        player = ExoPlayer.Builder(this)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(), true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_LOCAL)
            .build()
        val lib = app.store.now
        player.repeatMode = lib.session.repeat
        player.setPlaybackSpeed(lib.settings.speed)
        val songs = lib.existing(lib.session.queue)
        if (songs.isNotEmpty()) {
            val current = lib.session.queue.getOrNull(lib.session.index)
            val at = songs.indexOfFirst { it.id == current }
            player.setMediaItems(songs.map { it.mediaItem() }, at.coerceAtLeast(0), if (at >= 0) lib.session.position else 0)
            player.prepare()
        }
        player.addListener(listener)
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        session = MediaSession.Builder(this, player).setSessionActivity(open).setCallback(callback).build()
        makeEq(player.audioSessionId)
        scope.launch { app.store.library.map { it.settings.eq }.distinctUntilChanged().collect { applyEq() } }
        scope.launch { app.store.library.map { it.liked }.distinctUntilChanged().collect { likeButton() } }
        scope.launch { sleepTimer.collect { player.pauseAtEndOfMediaItems = it?.endOfSong == true } }
        scope.launch { tick() }
    }

    override fun onGetSession(info: MediaSession.ControllerInfo) = session

    private val callback = object : MediaSession.Callback {
        override fun onConnect(s: MediaSession, c: MediaSession.ControllerInfo): MediaSession.ConnectionResult =
            MediaSession.ConnectionResult.AcceptedResultBuilder(s)
                .setAvailableSessionCommands(MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon().add(like).build())
                .build()

        override fun onCustomCommand(s: MediaSession, c: MediaSession.ControllerInfo, cmd: SessionCommand, args: Bundle): ListenableFuture<SessionResult> {
            if (cmd.customAction == like.customAction) player.currentMediaItem?.let { app.store.toggleLike(it.mediaId) }
            return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
        }

        // controllers only send the id, the file belongs to the library
        override fun onAddMediaItems(s: MediaSession, c: MediaSession.ControllerInfo, items: List<MediaItem>): ListenableFuture<List<MediaItem>> =
            Futures.immediateFuture(items.mapNotNull { app.store.now.songs[it.mediaId]?.mediaItem() })
    }

    private fun likeButton() {
        val liked = player.currentMediaItem?.mediaId in app.store.now.liked
        session?.setCustomLayout(ImmutableList.of(
            CommandButton.Builder(if (liked) CommandButton.ICON_HEART_FILLED else CommandButton.ICON_HEART_UNFILLED)
                .setDisplayName(if (liked) "Unlike" else "Like").setSessionCommand(like).build(),
        ))
    }

    private var listened = 0.0
    private var counted = false

    private val listener = object : Player.Listener {
        override fun onMediaItemTransition(item: MediaItem?, reason: Int) {
            listened = 0.0
            counted = false
            likeButton()
            remember()
        }
        override fun onTimelineChanged(t: androidx.media3.common.Timeline, reason: Int) = remember()
        override fun onRepeatModeChanged(mode: Int) = remember()
        override fun onAudioSessionIdChanged(id: Int) = makeEq(id)
        override fun onIsPlayingChanged(playing: Boolean) {
            if (!playing) remember()
        }
        override fun onPlayWhenReadyChanged(ready: Boolean, reason: Int) {
            if (reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM) sleepTimer.value = null
        }
        override fun onPlayerError(e: PlaybackException) {
            Log.w("Melodify", "cannot play ${player.currentMediaItem?.mediaId}", e)
            app.downloads.messages.tryEmit("Could not play that file")
            if (player.hasNextMediaItem()) {
                player.seekToNextMediaItem()
                player.prepare()
            }
        }
    }

    private suspend fun tick() {
        var n = 0
        while (true) {
            delay(1000)
            val s = sleepTimer.value
            if (s != null && !s.endOfSong && System.currentTimeMillis() >= s.at) {
                sleepTimer.value = null
                player.pause()
            }
            if (!player.isPlaying) continue
            listened += 1
            val id = player.currentMediaItem?.mediaId ?: continue
            val half = player.duration.takeIf { it > 0 }?.let { it / 2000.0 } ?: 30.0
            // a play counts after 30 seconds, or half of a short song
            if (!counted && listened >= minOf(30.0, half)) {
                counted = true
                app.store.updateSong(id) { it.copy(playCount = it.playCount + 1, lastPlayed = System.currentTimeMillis()) }
            }
            if (++n % 10 == 0) remember()
        }
    }

    private fun remember() {
        val ids = List(player.mediaItemCount) { player.getMediaItemAt(it).mediaId }
        app.store.update {
            it.copy(session = it.session.copy(queue = ids, index = player.currentMediaItemIndex, position = player.currentPosition, repeat = player.repeatMode))
        }
    }

    private fun makeEq(id: Int) {
        eq?.release()
        // some phones have no equalizer effect
        eq = if (id == C.AUDIO_SESSION_ID_UNSET) null else runCatching { Equalizer(0, id) }.getOrNull()
        applyEq()
    }

    private fun applyEq() {
        val e = eq ?: return
        val gains = EQ_PRESETS[app.store.now.settings.eq] ?: return
        runCatching {
            val (lo, hi) = e.bandLevelRange
            for (b in 0 until e.numberOfBands) {
                val hz = e.getCenterFreq(b.toShort()) / 1000
                val near = EQ_FREQS.indices.minBy { abs(Math.log(EQ_FREQS[it].toDouble() / hz)) }
                e.setBandLevel(b.toShort(), (gains[near] * 100).toInt().coerceIn(lo.toInt(), hi.toInt()).toShort())
            }
            e.enabled = gains.any { it != 0f }
        }
    }

    override fun onDestroy() {
        remember()
        app.store.save()
        scope.cancel()
        eq?.release()
        session?.release()
        player.release()
        session = null
        super.onDestroy()
    }
}
