package com.justmrkoala.melodify.ui

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.justmrkoala.melodify.Melodify
import com.justmrkoala.melodify.core.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job as CoroutineJob
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

sealed interface Screen {
    data object Home : Screen
    data object Search : Screen
    data object Library : Screen
    data object Liked : Screen
    data object Downloads : Screen
    data object Settings : Screen
    data class ArtistOf(val name: String) : Screen
    data class PlaylistOf(val id: String) : Screen
}

data class SearchResults(
    val songs: List<Remote> = emptyList(),
    val videos: List<Remote> = emptyList(),
    val artists: List<Artist> = emptyList(),
    val playlist: String? = null,
)

sealed interface Load<out T> {
    data object Busy : Load<Nothing>
    data class Ok<T>(val value: T) : Load<T>
    data class Failed(val why: String) : Load<Nothing>
}

class AppModel(application: Application) : AndroidViewModel(application) {
    val app = application as Melodify
    val store get() = app.store
    val player get() = app.player

    // navigation
    val stack = mutableStateListOf<Screen>(Screen.Home)
    var nowPlaying by mutableStateOf(false)
    fun open(s: Screen) {
        nowPlaying = false
        if (s is Screen.Home || s is Screen.Search || s is Screen.Library) {
            stack.clear()
            if (s != Screen.Home) stack += Screen.Home
        }
        if (stack.lastOrNull() != s) stack += s
    }
    fun back() { if (stack.size > 1) stack.removeAt(stack.lastIndex) }

    // search
    var query by mutableStateOf("")
    var results by mutableStateOf<Load<SearchResults>?>(null)
    private var searching: CoroutineJob? = null

    fun openSearch(q: String) {
        query = q
        open(Screen.Search)
        search()
    }

    fun clearSearch() {
        searching?.cancel()
        query = ""
        results = null
    }

    fun search() {
        val q = query.trim()
        if (q.isEmpty()) return
        searching?.cancel()
        results = Load.Busy
        val url = YtMusic.looksLikeUrl(q)
        if (!url) store.update { it.copy(recentSearches = (listOf(q) + it.recentSearches.filter { r -> r != q }).take(12)) }
        searching = viewModelScope.launch {
            results = attempt {
                if (url) {
                    val (name, songs) = YtMusic.resolve(q)
                    SearchResults(songs = songs, playlist = name)
                } else coroutineScope {
                    // songs decide whether the search worked, the rest is extra
                    val videos = async { runCatching { YtMusic.videos(q) }.getOrDefault(emptyList()) }
                    val artists = async { runCatching { YtMusic.artists(q) }.getOrDefault(emptyList()) }
                    val songs = YtMusic.songs(q)
                    SearchResults(songs, videos.await(), artists.await())
                }
            }
        }
    }

    // artist pages, once per session
    val artists = mutableStateMapOf<String, Load<ArtistPage>>()
    fun loadArtist(name: String, retry: Boolean = false) {
        val key = norm(name)
        if (!retry && artists[key] != null) return
        artists[key] = Load.Busy
        viewModelScope.launch { artists[key] = attempt { YtMusic.artistPage(name) } }
    }

    // lyrics
    val lyrics = mutableStateMapOf<String, Load<Lyrics>>()
    fun loadLyrics(s: Song, force: Boolean = false) {
        if (!force && (lyrics[s.id] is Load.Ok || lyrics[s.id] is Load.Busy)) return
        lyrics[s.id] = Load.Busy
        viewModelScope.launch { lyrics[s.id] = attempt { app.lyrics.get(s, force) } }
    }

    private suspend fun <T> attempt(block: suspend () -> T): Load<T> = withContext(Dispatchers.IO) {
        try {
            Load.Ok(block())
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: java.net.UnknownHostException) {
            Load.Failed("No internet connection")
        } catch (e: Exception) {
            Load.Failed(e.message ?: "Something went wrong")
        }
    }

    fun say(text: String) { app.downloads.messages.tryEmit(text) }

    /** Plays a found song: right away when it is here, otherwise after downloading. */
    fun playRemote(r: Remote) {
        if (r.id in store.now.songs) player.play(listOf(r.id)) else {
            app.downloads.enqueue(listOf(r), play = true)
            say("Downloading \"${r.title}\", it plays when ready")
        }
    }

    fun delete(s: Song) {
        player.forget(s.id)
        store.deleteSong(s.id)
        say("Deleted \"${s.title}\"")
    }
}
