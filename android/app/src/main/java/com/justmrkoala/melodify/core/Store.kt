package com.justmrkoala.melodify.core

import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import java.io.File

val AppJson = Json { ignoreUnknownKeys = true; encodeDefaults = true }

/** Holds the library in memory and writes it to one JSON file shortly after a change. */
@OptIn(FlowPreview::class)
class Store(private val root: File, scope: CoroutineScope) {
    private val file = File(root, "library.json")
    val music = File(root, "music").apply { mkdirs() }
    val artwork = File(root, "artwork").apply { mkdirs() }

    private val state = MutableStateFlow(load())
    val library: StateFlow<Library> = state
    val now: Library get() = state.value

    init {
        scope.launch(Dispatchers.IO) { state.drop(1).debounce(400).collect { save(it) } }
    }

    fun update(change: (Library) -> Library) = state.update(change)

    fun updateSong(id: String, change: (Song) -> Song) = update { l ->
        l.songs[id]?.let { l.copy(songs = l.songs + (id to change(it))) } ?: l
    }

    private fun load(): Library {
        if (!file.exists()) return Library()
        return try {
            AppJson.decodeFromString(Library.serializer(), file.readText())
        } catch (e: Exception) {
            // keep the unreadable file instead of overwriting it
            Log.e("Melodify", "library is unreadable", e)
            file.copyTo(File(root, "library.broken.json"), overwrite = true)
            Library()
        }
    }

    @Synchronized
    fun save(l: Library = now) {
        try {
            val tmp = File(root, "library.json.tmp")
            tmp.writeText(AppJson.encodeToString(Library.serializer(), l))
            if (!tmp.renameTo(file)) Log.e("Melodify", "library could not be saved")
        } catch (e: java.io.IOException) {
            Log.e("Melodify", "library could not be saved", e)
        }
    }

    fun toggleLike(id: String) = update { l ->
        l.copy(liked = if (id in l.liked) l.liked - id else listOf(id) + l.liked)
    }

    fun createPlaylist(name: String, songs: List<String> = emptyList()): String {
        val id = java.util.UUID.randomUUID().toString()
        update { it.copy(playlists = it.playlists + Playlist(id, name.trim(), songs, System.currentTimeMillis())) }
        return id
    }

    fun changePlaylist(id: String, change: (Playlist) -> Playlist) = update { l ->
        l.copy(playlists = l.playlists.map { if (it.id == id) change(it) else it })
    }

    fun deleteSong(id: String) {
        val s = now.songs[id] ?: return
        update { l ->
            l.copy(
                songs = l.songs - id,
                liked = l.liked - id,
                playlists = l.playlists.map { it.copy(songs = it.songs - id) },
            )
        }
        File(s.file).delete()
        s.art?.let { File(it).delete() }
    }
}
