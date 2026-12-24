package com.justmrkoala.melodify.core

import android.content.ComponentName
import androidx.core.content.ContextCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import com.justmrkoala.melodify.Melodify
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

data class PlayerUi(
    val current: String? = null,
    val playing: Boolean = false,
    val queue: List<String> = emptyList(),
    val index: Int = 0,
    val repeat: Int = Player.REPEAT_MODE_OFF,
)

/** The screens' connection to [PlayerService]. Use it from the main thread. */
class PlayerLink(private val app: Melodify) {
    private val state = MutableStateFlow(PlayerUi())
    val ui: StateFlow<PlayerUi> = state
    private var future: ListenableFuture<MediaController>? = null
    private var c: MediaController? = null
    private val waiting = mutableListOf<(MediaController) -> Unit>()

    fun connect() {
        if (future != null) return
        val f = MediaController.Builder(app, SessionToken(app, ComponentName(app, PlayerService::class.java))).buildAsync()
        future = f
        f.addListener({
            val ctl = runCatching { f.get() }.getOrNull()
            if (ctl == null) {
                if (future === f) future = null
                return@addListener
            }
            c = ctl
            ctl.addListener(object : Player.Listener {
                override fun onEvents(p: Player, e: Player.Events) = refresh()
            })
            refresh()
            waiting.toList().also { waiting.clear() }.forEach { it(ctl) }
        }, ContextCompat.getMainExecutor(app))
    }

    fun disconnect() {
        future?.let { MediaController.releaseFuture(it) }
        future = null
        c = null
    }

    private fun run(block: (MediaController) -> Unit) {
        val ctl = c
        if (ctl != null) block(ctl) else {
            waiting += block
            connect()
        }
    }

    private fun refresh() {
        val p = c ?: return
        state.value = PlayerUi(
            p.currentMediaItem?.mediaId,
            p.playWhenReady && p.playbackState != Player.STATE_ENDED && p.playbackState != Player.STATE_IDLE,
            List(p.mediaItemCount) { p.getMediaItemAt(it).mediaId }, p.currentMediaItemIndex, p.repeatMode,
        )
    }

    /** Position in seconds. */
    fun position(): Double = (c?.currentPosition ?: 0) / 1000.0
    fun duration(): Double = (c?.duration?.takeIf { it > 0 } ?: 0) / 1000.0

    private fun item(id: String) = MediaItem.Builder().setMediaId(id).build()

    fun play(ids: List<String>, start: Int = 0, shuffle: Boolean = app.store.now.session.shuffle) = run { p ->
        if (ids.isEmpty()) return@run
        val first = ids[start.coerceIn(ids.indices)]
        val list = if (shuffle) listOf(first) + (ids - first).shuffled() else ids
        app.store.update { it.copy(session = it.session.copy(shuffle = shuffle, original = ids)) }
        p.setMediaItems(list.map(::item), if (shuffle) 0 else start, 0)
        p.prepare()
        p.play()
    }

    /** For a finished download, called from a background thread. */
    fun playWhenReady(id: String) {
        app.scope.launch(Dispatchers.Main) { play(listOf(id), shuffle = app.store.now.session.shuffle) }
    }

    fun toggle() = run { p ->
        if (state.value.playing) p.pause() else {
            if (p.playbackState == Player.STATE_ENDED) p.seekTo(0, 0)
            if (p.playbackState == Player.STATE_IDLE) p.prepare()
            p.play()
        }
    }

    fun next() = run { it.seekToNext() }
    fun previous() = run { it.seekToPrevious() }
    fun seek(secs: Double) = run { it.seekTo((secs * 1000).toLong()) }
    fun jump(index: Int) = run { it.seekTo(index, 0); it.play() }
    fun removeAt(index: Int) = run { it.removeMediaItem(index) }
    fun setSpeed(v: Float) = run { it.setPlaybackSpeed(v) }
    fun cycleRepeat() = run {
        it.repeatMode = when (it.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
    }

    fun playNext(ids: List<String>) = run { p ->
        if (p.mediaItemCount == 0) play(ids) else p.addMediaItems(p.currentMediaItemIndex + 1, ids.map(::item))
    }

    fun enqueue(ids: List<String>) = run { p -> if (p.mediaItemCount == 0) play(ids) else p.addMediaItems(ids.map(::item)) }

    /** Reorders the queue around the current song without interrupting it. */
    fun toggleShuffle() = run { p ->
        val s = app.store.now.session
        val on = !s.shuffle
        val ids = List(p.mediaItemCount) { p.getMediaItemAt(it).mediaId }
        val at = p.currentMediaItemIndex
        app.store.update { it.copy(session = it.session.copy(shuffle = on, original = if (on) ids else s.original)) }
        if (ids.size < 2) return@run
        val rest = ids.filterIndexed { i, _ -> i != at }
        val (before, after) = if (on) emptyList<String>() to rest.shuffled() else {
            val order = s.original.withIndex().associate { it.value to it.index }
            val sorted = rest.sortedBy { order[it] ?: Int.MAX_VALUE }
            val mine = order[ids[at]] ?: 0
            sorted.partition { (order[it] ?: Int.MAX_VALUE) < mine }
        }
        if (at + 1 < ids.size) p.removeMediaItems(at + 1, ids.size)
        if (at > 0) p.removeMediaItems(0, at)
        p.addMediaItems(after.map(::item))
        if (before.isNotEmpty()) p.addMediaItems(0, before.map(::item))
    }

    /** Takes a deleted song out of the queue. */
    fun forget(id: String) = run { p ->
        for (i in p.mediaItemCount - 1 downTo 0) if (p.getMediaItemAt(i).mediaId == id) p.removeMediaItem(i)
    }
}
