package com.justmrkoala.melodify

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import com.justmrkoala.melodify.core.Downloader
import com.justmrkoala.melodify.core.LyricsRepo
import com.justmrkoala.melodify.core.PlayerLink
import com.justmrkoala.melodify.core.Store
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.IOException

/** Everything that lives as long as the process: library, downloads and lyrics. */
class Melodify : Application() {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    lateinit var store: Store
    lateinit var lyrics: LyricsRepo
    lateinit var downloads: Downloader
    lateinit var player: PlayerLink

    override fun onCreate() {
        super.onCreate()
        store = Store(filesDir, scope)
        lyrics = LyricsRepo(filesDir)
        downloads = Downloader(this)
        player = PlayerLink(this)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(DOWNLOADS, "Downloads", NotificationManager.IMPORTANCE_LOW),
        )
        // songs whose lyrics could not be looked up earlier (no connection)
        scope.launch(Dispatchers.IO) {
            delay(10_000)
            for (s in store.now.songs.values) {
                if (lyrics.has(s.id)) continue
                try {
                    lyrics.get(s)
                } catch (_: IOException) {
                    return@launch
                }
                delay(700)
            }
        }
    }

    companion object {
        const val DOWNLOADS = "downloads"
    }
}
