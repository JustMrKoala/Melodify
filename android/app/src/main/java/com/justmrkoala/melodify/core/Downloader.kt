package com.justmrkoala.melodify.core

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Uri
import android.media.MediaMetadataRetriever
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.justmrkoala.melodify.MainActivity
import com.justmrkoala.melodify.Melodify
import com.justmrkoala.melodify.R
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.sample
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.time.OffsetDateTime
import java.util.concurrent.ConcurrentHashMap
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull

enum class JobState { Queued, Offline, WaitingForWifi, Preparing, Running, Failed;
    val active get() = this != Failed
}

data class Job(
    val song: Remote,
    val state: JobState = JobState.Queued,
    val progress: Float = 0f,
    val error: String = "",
    val play: Boolean = false,
)

/** Download queue. The work itself runs while [DownloadService] keeps the app alive. */
class Downloader(private val app: Melodify) {
    private val state = MutableStateFlow<List<Job>>(emptyList())
    val jobs: StateFlow<List<Job>> = state

    /** Messages for the user, shown as a snackbar. */
    val messages = MutableSharedFlow<String>(extraBufferCapacity = 8)

    private val running = ConcurrentHashMap.newKeySet<String>()
    private val cancelled = ConcurrentHashMap.newKeySet<String>()
    private val toolLock = Mutex()
    private var toolReady = false
    private var lastUpdate = 0L

    /** Queues the songs that are not in the library yet. */
    fun enqueue(songs: List<Remote>, play: Boolean = false) {
        val have = app.store.now.songs
        val todo = songs.filter { it.id !in have }.distinctBy { it.id }
        if (todo.isEmpty()) return
        val ids = todo.map { it.id }.toSet()
        cancelled.removeAll(ids)
        state.update { list ->
            val active = list.filter { it.state.active }.map { it.song.id }.toSet()
            list.filterNot { it.song.id in ids && !it.state.active }
                .map { if (play && it.song.id in ids) it.copy(play = true) else it } +
                todo.filterNot { it.id in active }.map { Job(it, play = play) }
        }
        remember()
        start()
    }

    /** Continues what was left when the app was closed. */
    fun resume() {
        val left = app.store.now.pending
        if (left.isNotEmpty() && state.value.isEmpty()) enqueue(left)
    }

    fun retry(id: String) = state.value.find { it.song.id == id }?.let { enqueue(listOf(it.song), it.play) }

    fun cancel(id: String) {
        cancelled += id
        YoutubeDL.getInstance().destroyProcessById(id)
        state.update { l -> l.filterNot { it.song.id == id } }
        remember()
    }

    fun cancelAll() = state.value.forEach { cancel(it.song.id) }

    private fun remember() = app.store.update { l -> l.copy(pending = state.value.map { it.song }) }

    private fun set(id: String, change: (Job) -> Job) =
        state.update { l -> l.map { if (it.song.id == id) change(it) else it } }

    private fun start() {
        try {
            ContextCompat.startForegroundService(app, Intent(app, DownloadService::class.java))
        } catch (e: IllegalStateException) {
            // not allowed from the background; downloads still run while the app is open
            Log.w("Melodify", "download service not started", e)
        }
        pump()
    }

    private fun pump() {
        synchronized(running) {
            while (running.size < app.store.now.settings.parallel) {
                val next = state.value.firstOrNull { it.state == JobState.Queued && it.song.id !in running } ?: return
                val id = next.song.id
                running += id
                app.scope.launch(Dispatchers.IO) {
                    try {
                        run(next)
                    } finally {
                        running -= id
                        remember()
                        pump()
                    }
                }
            }
        }
    }

    private suspend fun run(job: Job) {
        val s = job.song
        try {
            awaitNetwork(s.id)
            set(s.id) { it.copy(state = JobState.Preparing) }
            prepare()
            val file = try {
                fetch(s)
            } catch (e: Exception) {
                if (e is CancellationException || s.id in cancelled) throw e
                // a lost connection is worth waiting for, otherwise try a newer yt-dlp
                if (blocked() != null) awaitNetwork(s.id) else if (!updateTool()) throw e
                fetch(s)
            }
            if (s.id in cancelled) {
                file.delete()
                return
            }
            finish(s, file)
            val play = state.value.find { it.song.id == s.id }?.play ?: false
            state.update { l -> l.filterNot { it.song.id == s.id } }
            if (play) app.player.playWhenReady(s.id)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (s.id in cancelled) return
            Log.w("Melodify", "download of ${s.id} failed", e)
            val line = e.message.orEmpty().lines().lastOrNull { "ERROR" in it } ?: e.message ?: "Unknown error"
            set(s.id) { it.copy(state = JobState.Failed, error = line.replace(Regex("""^ERROR:\s*(\[\w+]\s*[\w-]+:\s*)?"""), "").take(200)) }
            messages.tryEmit("Could not download \"${s.title}\"")
        }
    }

    /** Why downloading is not possible right now, null when it is. */
    private fun blocked(): JobState? {
        val cm = app.getSystemService(ConnectivityManager::class.java)
        return when {
            cm.activeNetwork == null -> JobState.Offline
            app.store.now.settings.wifiOnly && cm.isActiveNetworkMetered -> JobState.WaitingForWifi
            else -> null
        }
    }

    private suspend fun awaitNetwork(id: String) {
        while (id !in cancelled) {
            val why = blocked() ?: return
            set(id) { it.copy(state = why) }
            delay(3000)
        }
        throw IOException("Cancelled")
    }

    /** Unpacks yt-dlp and its Python on first use. */
    private suspend fun prepare() = toolLock.withLock {
        if (!toolReady) {
            YoutubeDL.getInstance().init(app)
            toolReady = true
        }
    }

    private suspend fun updateTool(): Boolean = toolLock.withLock {
        if (System.currentTimeMillis() - lastUpdate < 6 * 3600_000L) return@withLock false
        lastUpdate = System.currentTimeMillis()
        runCatching { YoutubeDL.getInstance().updateYoutubeDL(app, YoutubeDL.UpdateChannel._STABLE) }.isSuccess
    }

    suspend fun updateNow(): String = withContext(Dispatchers.IO) {
        try {
            prepare()
            toolLock.withLock { YoutubeDL.getInstance().updateYoutubeDL(app, YoutubeDL.UpdateChannel._STABLE) }
            "yt-dlp ${YoutubeDL.getInstance().versionName(app) ?: ""} is up to date"
        } catch (e: Exception) {
            "Could not update yt-dlp: ${e.message}"
        }
    }

    private fun fetch(s: Remote): File {
        val dir = File(app.cacheDir, "dl/${s.id}").apply { deleteRecursively(); mkdirs() }
        try {
            val req = YoutubeDLRequest("https://www.youtube.com/watch?v=${s.id}")
                .addOption("--no-playlist")
                .addOption("--no-mtime")
                .addOption("--fixup", "never")
                .addOption("-f", "bestaudio[ext=m4a]/bestaudio")
                .addOption("-o", "${dir.absolutePath}/audio.%(ext)s")
            YoutubeDL.getInstance().execute(req, s.id) { pct, _, _ ->
                set(s.id) { it.copy(state = JobState.Running, progress = (pct / 100f).coerceIn(0f, 1f)) }
            }
            val got = dir.listFiles()?.firstOrNull { it.name.startsWith("audio.") && it.extension != "part" && it.length() > 0 }
                ?: throw IOException("yt-dlp finished without a file")
            val out = File(app.store.music, "${s.id}.${got.extension}")
            got.copyTo(out, overwrite = true)
            return out
        } finally {
            dir.deleteRecursively()
        }
    }

    private fun finish(s: Remote, file: File) {
        val art = File(app.store.artwork, "${s.id}.jpg")
        val frames = listOf("maxresdefault", "hq720", "mqdefault").map { "https://i.ytimg.com/vi/${s.id}/$it.jpg" }
        val color = Artwork.save((if ("googleusercontent" in s.cover) listOf(s.cover) else emptyList()) + frames, art)
        val (artist, title) = if (s.raw) splitArtistTitle(s.title, s.artist) else s.artist to s.title
        val song = Song(
            id = s.id, title = title, artist = artist, album = s.album, file = file.absolutePath,
            duration = if (s.duration > 0) s.duration else tags(file.absolutePath).second,
            videoId = s.id, art = art.absolutePath.takeIf { color != null }, color = color,
            addedAt = if (s.addedAt > 0) s.addedAt else System.currentTimeMillis(), playCount = s.playCount,
        )
        app.store.update { it.copy(songs = it.songs + (s.id to song)) }
        runCatching { app.lyrics.get(song) }
    }

    /** Title, artist, album and duration from a file. */
    private fun tags(path: String): Pair<Triple<String?, String?, String?>, Double> {
        val m = MediaMetadataRetriever()
        return try {
            m.setDataSource(path)
            fun k(key: Int) = m.extractMetadata(key)?.takeIf { it.isNotBlank() }
            Triple(k(MediaMetadataRetriever.METADATA_KEY_TITLE), k(MediaMetadataRetriever.METADATA_KEY_ARTIST), k(MediaMetadataRetriever.METADATA_KEY_ALBUM)) to
                (k(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toDoubleOrNull() ?: 0.0) / 1000
        } catch (e: RuntimeException) {
            Triple(null, null, null) to 0.0
        } finally {
            m.release()
        }
    }

    /** Copies audio files from the phone into the library. Returns how many worked. */
    suspend fun importFiles(uris: List<Uri>): Int = withContext(Dispatchers.IO) {
        var n = 0
        for (uri in uris) {
            try {
                val name = app.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)
                    ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "Song"
                val id = "local-" + java.util.UUID.randomUUID()
                val file = File(app.store.music, "$id.${name.substringAfterLast('.', "mp3")}")
                (app.contentResolver.openInputStream(uri) ?: continue).use { i -> file.outputStream().use { i.copyTo(it) } }
                val (t, dur) = tags(file.absolutePath)
                if (dur <= 0) {
                    file.delete()
                    continue
                }
                val (artist, title) = splitArtistTitle(name.substringBeforeLast('.'), "")
                val art = File(app.store.artwork, "$id.jpg")
                val color = MediaMetadataRetriever().run {
                    try { setDataSource(file.absolutePath); embeddedPicture } finally { release() }
                }?.let { Artwork.save(it, art) }
                val song = Song(id, t.first ?: title, t.second ?: artist, t.third ?: "", file.absolutePath, dur,
                    art = art.absolutePath.takeIf { color != null }, color = color, addedAt = System.currentTimeMillis())
                app.store.update { it.copy(songs = it.songs + (id to song)) }
                runCatching { app.lyrics.get(song) }
                n++
            } catch (e: IOException) {
                Log.w("Melodify", "import failed", e)
            }
        }
        n
    }

    /**
     * Takes over library.json of the desktop app: likes and playlists right
     * away, the songs themselves are downloaded again. Returns how many.
     */
    suspend fun importDesktop(uri: Uri): Int = withContext(Dispatchers.IO) {
        val text = app.contentResolver.openInputStream(uri)?.use { it.reader().readText() } ?: throw IOException("Cannot read that file")
        val d = parseDesktop(text)
        app.store.update { l ->
            l.copy(
                liked = (l.liked + d.liked).distinct(),
                playlists = l.playlists + d.playlists.filter { p -> l.playlists.none { it.id == p.id } },
            )
        }
        val todo = d.songs.filter { it.id !in app.store.now.songs }
        enqueue(todo)
        todo.size
    }
}

class DesktopLibrary(val songs: List<Remote>, val liked: List<String>, val playlists: List<Playlist>)

/** Reads the desktop library. Songs without a YouTube id only exist on the PC and are skipped. */
fun parseDesktop(text: String): DesktopLibrary {
    val root = try {
        Json.parseToJsonElement(text) as JsonObject
    } catch (e: Exception) {
        throw IOException("That is not a Melodify library.json")
    }
    fun JsonObject.p(k: String) = this[k] as? JsonPrimitive
    fun ids(e: Any?) = (e as? JsonArray).orEmpty().mapNotNull { (it as? JsonPrimitive)?.contentOrNull }
    val songs = root["songs"] as? JsonObject ?: throw IOException("That is not a Melodify library.json")
    val byId = HashMap<String, String>()
    val list = songs.entries.mapNotNull { (key, v) ->
        val s = v as? JsonObject ?: return@mapNotNull null
        val vid = s.p("video_id")?.contentOrNull ?: return@mapNotNull null
        byId[key] = vid
        Remote(
            id = vid, title = s.p("title")?.contentOrNull ?: "Unknown", artist = s.p("artist")?.contentOrNull ?: "Unknown artist",
            album = s.p("album")?.contentOrNull.orEmpty(), duration = s.p("duration")?.doubleOrNull ?: 0.0,
            cover = s.p("thumbnail_url")?.contentOrNull ?: YtMusic.videoThumb(vid), playCount = s.p("play_count")?.intOrNull ?: 0,
            addedAt = runCatching { OffsetDateTime.parse(s.p("added_at")!!.contentOrNull).toInstant().toEpochMilli() }.getOrDefault(0),
        )
    }.sortedByDescending { it.playCount }
    val playlists = (root["playlists"] as? JsonArray).orEmpty().mapNotNull { e ->
        val p = e as? JsonObject ?: return@mapNotNull null
        Playlist(p.p("id")?.contentOrNull ?: return@mapNotNull null, p.p("name")?.contentOrNull ?: "Playlist", ids(p["songs"]).mapNotNull { byId[it] })
    }
    return DesktopLibrary(list, ids(root["liked"]).mapNotNull { byId[it] }, playlists)
}

/** Keeps downloads running, with a progress notification, while the app is in the background. */
class DownloadService : Service() {
    private val scope = MainScope()
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val app = application as Melodify
        ServiceCompat.startForeground(this, ID, notification(app.downloads.jobs.value), if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0)
        val nm = getSystemService(android.app.NotificationManager::class.java)
        @OptIn(kotlinx.coroutines.FlowPreview::class)
        scope.launch {
            app.downloads.jobs.sample(500).collect { jobs ->
                if (jobs.none { it.state.active }) stopSelf() else nm.notify(ID, notification(jobs))
            }
        }
        // sample() stays silent when nothing changes any more
        scope.launch {
            while (true) {
                delay(3000)
                if (app.downloads.jobs.value.none { it.state.active }) stopSelf()
            }
        }
    }

    private var total = 0

    private fun notification(jobs: List<Job>): Notification {
        val active = jobs.filter { it.state.active }
        total = maxOf(total, active.size)
        val current = active.firstOrNull { it.state == JobState.Running } ?: active.firstOrNull()
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return NotificationCompat.Builder(this, Melodify.DOWNLOADS)
            .setSmallIcon(R.drawable.ic_note)
            .setContentTitle(if (active.size == 1) "Downloading ${current?.song?.title}" else "Downloading ${active.size} songs")
            .setContentText(if (active.size == 1) current?.song?.artist else current?.song?.title)
            .setProgress(100, ((total - active.size + (current?.progress ?: 0f)) / total.coerceAtLeast(1) * 100).toInt(), current?.state == JobState.Preparing)
            .setOngoing(true).setOnlyAlertOnce(true).setContentIntent(open).build()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int) = START_NOT_STICKY

    override fun onTimeout(startId: Int, fgsType: Int) = stopSelf()

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    private companion object { const val ID = 7 }
}
