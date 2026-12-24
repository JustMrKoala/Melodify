package com.justmrkoala.melodify.core

import kotlinx.serialization.Serializable

@Serializable
data class Song(
    val id: String,
    val title: String,
    val artist: String,
    val album: String = "",
    val file: String = "",
    val duration: Double = 0.0,
    val videoId: String? = null,
    /** Square cover saved on the phone. */
    val art: String? = null,
    /** Dominant colour of the cover, used for gradients. */
    val color: Int? = null,
    val addedAt: Long = 0,
    val lastPlayed: Long = 0,
    val playCount: Int = 0,
    val lyricsOffset: Double = 0.0,
)

@Serializable
data class Playlist(val id: String, val name: String, val songs: List<String> = emptyList(), val created: Long = 0)

/** A song found online, or waiting to be downloaded. */
@Serializable
data class Remote(
    val id: String,
    val title: String,
    val artist: String,
    val album: String = "",
    val duration: Double = 0.0,
    val cover: String = "",
    val plays: Long = 0,
    /** An official release rather than an upload by anyone. */
    val official: Boolean = false,
    /** Title and artist are still the video title and the channel. */
    val raw: Boolean = false,
    /** Kept from the desktop library on import. */
    val playCount: Int = 0,
    val addedAt: Long = 0,
)

@Serializable
data class Settings(
    val accent: Int = 0xFF7B61FF.toInt(),
    val wifiOnly: Boolean = false,
    val parallel: Int = 2,
    val eq: String = "Flat",
    val speed: Float = 1f,
)

@Serializable
data class Session(
    val queue: List<String> = emptyList(),
    /** Order before shuffling. */
    val original: List<String> = emptyList(),
    val index: Int = 0,
    val position: Long = 0,
    val shuffle: Boolean = false,
    val repeat: Int = 0,
)

@Serializable
data class Library(
    val songs: Map<String, Song> = emptyMap(),
    val playlists: List<Playlist> = emptyList(),
    val liked: List<String> = emptyList(),
    val recentSearches: List<String> = emptyList(),
    /** Downloads that were not finished when the app closed. */
    val pending: List<Remote> = emptyList(),
    val settings: Settings = Settings(),
    val session: Session = Session(),
) {
    fun existing(ids: List<String>): List<Song> = ids.mapNotNull { songs[it] }
    fun byArtist(name: String): List<Song> {
        val key = norm(name)
        return songs.values.filter { s -> s.artist.split(", ", " & ").any { norm(it) == key } || norm(s.artist) == key }
            .sortedByDescending { it.playCount }
    }
}

data class Artist(val id: String, val name: String, val audience: String = "", val image: String = "")

data class ArtistPage(val artist: Artist, val songs: List<Remote>)

@Serializable
data class Line(val at: Double, val text: String)

@Serializable
data class Lyrics(val synced: List<Line> = emptyList(), val plain: String = "", val instrumental: Boolean = false) {
    val empty get() = synced.isEmpty() && plain.isBlank() && !instrumental
    fun lineAt(t: Double): Int = synced.indexOfLast { it.at <= t }
}
