package com.justmrkoala.melodify.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.util.concurrent.TimeUnit

val Http: OkHttpClient = OkHttpClient.Builder()
    .connectTimeout(10, TimeUnit.SECONDS)
    .readTimeout(15, TimeUnit.SECONDS)
    .build()

/** Walks object keys and array indexes, null when something is missing. */
private fun JsonElement?.at(vararg path: Any): JsonElement? {
    var e = this
    for (p in path) {
        e = when (p) {
            is String -> (e as? JsonObject)?.get(p)
            is Int -> (e as? JsonArray)?.getOrNull(p)
            else -> null
        }
    }
    return e
}

private val JsonElement?.str: String? get() = (this as? JsonPrimitive)?.contentOrNull
private val JsonElement?.list: List<JsonElement> get() = (this as? JsonArray) ?: emptyList()
private fun JsonElement?.text(): String = at("runs").list.joinToString("") { it.at("text").str.orEmpty() }

/** YouTube Music through the internal API of its website, like the desktop app. */
object YtMusic {
    private const val SONGS = "EgWKAQIIAWoKEAkQBRAKEAMQBA=="
    private const val VIDEOS = "EgWKAQIQAWoKEAkQChAFEAMQBA=="
    private const val ARTISTS = "EgWKAQIgAWoKEAkQChAFEAMQBA=="

    private fun call(endpoint: String, key: String, value: String, params: String? = null): JsonElement {
        val body = buildJsonObject {
            putJsonObject("context") {
                putJsonObject("client") {
                    put("clientName", "WEB_REMIX")
                    put("clientVersion", "1.20241127.01.00")
                    put("hl", "en")
                    put("gl", "US")
                }
            }
            put(key, value)
            if (params != null) put("params", params)
        }
        val req = Request.Builder()
            .url("https://music.youtube.com/youtubei/v1/$endpoint?prettyPrint=false")
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .header("Origin", "https://music.youtube.com")
            .post(body.toString().toRequestBody("application/json".toMediaType()))
            .build()
        Http.newCall(req).execute().use { r ->
            if (!r.isSuccessful) throw IOException("YouTube Music answered ${r.code}")
            return Json.parseToJsonElement(r.body!!.string())
        }
    }

    private fun image(item: JsonElement?, size: Int = 544): String {
        val url = item.at("thumbnail", "musicThumbnailRenderer", "thumbnail", "thumbnails").list.lastOrNull().at("url").str ?: return ""
        val i = url.lastIndexOf('=')
        return if ("googleusercontent" in url && i > 0 && url.startsWith("w", i + 1)) "${url.substring(0, i)}=w$size-h$size-l90-rj" else url
    }

    internal fun parseDuration(s: String): Double? {
        val p = s.trim().split(':')
        if (p.size !in 2..3) return null
        return p.fold(0.0) { acc, x -> acc * 60 + (x.toIntOrNull() ?: return null) }
    }

    internal fun parseCount(s: String): Long {
        val word = s.trim().substringBefore(' ').replace(",", "")
        val mult = when (word.lastOrNull()) { 'K' -> 1e3; 'M' -> 1e6; 'B' -> 1e9; else -> 1.0 }
        return ((word.trimEnd('K', 'M', 'B').toDoubleOrNull() ?: 0.0) * mult).toLong()
    }

    private fun columns(item: JsonElement) =
        item.at("flexColumns").list.map { it.at("musicResponsiveListItemFlexColumnRenderer", "text") }

    private fun parseSong(item: JsonElement, official: Boolean): Remote? {
        val id = item.at("playlistItemData", "videoId").str ?: return null
        val cols = columns(item)
        val title = cols.firstOrNull().text()
        val artists = mutableListOf<String>()
        var album = ""
        var duration = 0.0
        var plays = 0L
        for (col in cols.drop(1)) {
            val runs = col.at("runs").list
            for (run in runs) {
                val t = run.at("text").str.orEmpty().trim()
                when (run.at("navigationEndpoint", "browseEndpoint", "browseEndpointContextSupportedConfigs", "browseEndpointContextMusicConfig", "pageType").str) {
                    "MUSIC_PAGE_TYPE_ARTIST", "MUSIC_PAGE_TYPE_USER_CHANNEL" -> artists += t
                    "MUSIC_PAGE_TYPE_ALBUM" -> album = t
                    else -> {
                        val d = parseDuration(t)
                        if (d != null) duration = d
                        else if (t.endsWith("plays") || t.endsWith("views")) plays = parseCount(t)
                    }
                }
            }
            // artists without a page of their own are plain text at the start
            if (artists.isEmpty()) {
                val first = runs.firstOrNull().at("text").str.orEmpty().trim()
                if (first.isNotEmpty() && first !in listOf("Song", "Video") && parseDuration(first) == null && !first.endsWith("plays")) {
                    artists += first
                }
            }
        }
        if (duration == 0.0) {
            duration = item.at("fixedColumns").list.firstNotNullOfOrNull {
                parseDuration(it.at("musicResponsiveListItemFixedColumnRenderer", "text").text())
            } ?: 0.0
        }
        if (title.isEmpty() || artists.isEmpty()) return null
        val artist = artists.joinToString(", ")
        return Remote(id, title, artist, album, duration, image(item).ifEmpty { videoThumb(id) }, plays, official)
    }

    fun videoThumb(id: String) = "https://i.ytimg.com/vi/$id/mqdefault.jpg"

    private fun shelves(v: JsonElement): List<JsonElement> {
        val list = listOf(
            v.at("contents", "tabbedSearchResultsRenderer", "tabs", 0, "tabRenderer", "content", "sectionListRenderer", "contents"),
            v.at("contents", "singleColumnBrowseResultsRenderer", "tabs", 0, "tabRenderer", "content", "sectionListRenderer", "contents"),
            v.at("contents", "twoColumnBrowseResultsRenderer", "secondaryContents", "sectionListRenderer", "contents"),
        ).firstOrNull { it != null }
        return list.list.mapNotNull { it.at("musicShelfRenderer") ?: it.at("musicPlaylistShelfRenderer") }
    }

    private fun items(shelf: JsonElement) = shelf.at("contents").list.mapNotNull { it.at("musicResponsiveListItemRenderer") }
    private fun allItems(v: JsonElement) = shelves(v).flatMap(::items)

    fun songs(query: String): List<Remote> =
        rankSongs(allItems(call("search", "query", query, SONGS)).mapNotNull { parseSong(it, true) }, query)

    fun videos(query: String): List<Remote> =
        allItems(call("search", "query", query, VIDEOS)).mapNotNull { parseSong(it, false)?.copy(raw = true) }

    fun artists(query: String): List<Artist> = allItems(call("search", "query", query, ARTISTS)).mapNotNull { item ->
        val id = item.at("navigationEndpoint", "browseEndpoint", "browseId").str ?: return@mapNotNull null
        val cols = columns(item)
        val audience = cols.getOrNull(1).text().split(" \u2022 ").getOrElse(1) { "" }
        Artist(id, cols.firstOrNull().text(), audience, image(item))
    }

    fun artistPage(name: String): ArtistPage {
        val found = artists(name)
        val artist = found.firstOrNull { norm(it.name) == norm(name) } ?: found.firstOrNull()
            ?: throw IOException("No artist called \"$name\" on YouTube Music")
        val page = call("browse", "browseId", artist.id)
        val top = shelves(page).firstOrNull()
        // the shelf title links to the full "Top songs" list, sorted by plays
        val full = top.at("title", "runs", 0, "navigationEndpoint", "browseEndpoint", "browseId").str
            ?.let { runCatching { allItems(call("browse", "browseId", it)) }.getOrNull() }
        var songs = (full ?: top?.let(::items).orEmpty()).mapNotNull { parseSong(it, true) }
        if (songs.size < 10) {
            songs = songs + songs(artist.name).filter { norm(artist.name) in norm(it.artist) }
        }
        return ArtistPage(artist, songs.distinctBy { norm(it.title) }.take(40))
    }

    fun looksLikeUrl(s: String) = Regex("""https?://\S+|(www\.|m\.|music\.)?youtu\S+/\S+""").matches(s.trim())

    private fun param(url: String, name: String) = Regex("""[?&]$name=([\w-]+)""").find(url)?.groupValues?.get(1)

    internal fun videoId(url: String): String? =
        param(url, "v") ?: Regex("""(?:youtu\.be/|/shorts/|/live/|/embed/)([\w-]{11})""").find(url)?.groupValues?.get(1)

    /** Resolves a pasted or shared link to a playlist or a single video. */
    fun resolve(url: String): Pair<String?, List<Remote>> {
        val video = videoId(url)
        val list = param(url, "list")
        // "RD" lists are endless mixes, those are treated as the single video
        if (list != null && (video == null || !list.startsWith("RD"))) {
            val v = call("browse", "browseId", if (list.startsWith("VL")) list else "VL$list")
            val songs = allItems(v).mapNotNull { parseSong(it, true) }
            if (songs.isNotEmpty()) {
                val header = v.at("contents", "twoColumnBrowseResultsRenderer", "tabs", 0, "tabRenderer", "content", "sectionListRenderer", "contents", 0)
                val h = header.at("musicResponsiveHeaderRenderer")
                    ?: header.at("musicEditablePlaylistDetailHeaderRenderer", "header", "musicResponsiveHeaderRenderer")
                return h.at("title").text().ifEmpty { "Playlist" } to songs
            }
        }
        if (video == null) throw IOException("That link is not a YouTube video or playlist")
        val req = Request.Builder().url("https://www.youtube.com/oembed?format=json&url=https://www.youtube.com/watch?v=$video").build()
        Http.newCall(req).execute().use { r ->
            if (!r.isSuccessful) throw IOException("That video is private or does not exist")
            val o = Json.parseToJsonElement(r.body!!.string())
            val (artist, title) = splitArtistTitle(o.at("title").str.orEmpty(), o.at("author_name").str.orEmpty())
            return null to listOf(Remote(video, title, artist, cover = videoThumb(video)))
        }
    }
}
