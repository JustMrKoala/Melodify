package com.justmrkoala.melodify.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Request
import java.io.File
import java.io.IOException
import kotlin.math.abs

/** Parses `[mm:ss.xx] text` lines; several timestamps per line are allowed. */
fun parseLrc(s: String): List<Line> {
    val stamp = Regex("""^\[(\d+):(\d+(?:\.\d+)?)]""")
    return s.lines().flatMap { raw ->
        var rest = raw.trim()
        val at = mutableListOf<Double>()
        while (true) {
            val m = stamp.find(rest) ?: break
            at += m.groupValues[1].toDouble() * 60 + m.groupValues[2].toDouble()
            rest = rest.substring(m.range.last + 1).trimStart()
        }
        at.map { Line(it, rest) }
    }.sortedBy { it.at }
}

/** Synced lyrics from lrclib.net, saved on the phone so they work offline. */
class LyricsRepo(root: File) {
    private val dir = File(root, "lyrics").apply { mkdirs() }
    private fun file(id: String) = File(dir, id.filter { it.isLetterOrDigit() || it == '_' || it == '-' } + ".json")

    fun has(id: String) = file(id).exists()

    /** Empty lyrics mean "looked up, nothing found". Throws without a connection. */
    fun get(s: Song, force: Boolean = false): Lyrics {
        val f = file(s.id)
        if (!force && f.exists()) {
            runCatching { return AppJson.decodeFromString(Lyrics.serializer(), f.readText()) }
        }
        val l = fetch(s.title, s.artist, s.duration) ?: Lyrics()
        f.writeText(AppJson.encodeToString(Lyrics.serializer(), l))
        return l
    }

    companion object {
        private fun request(path: String, vararg q: Pair<String, String>): String? {
            val url = "https://lrclib.net/api/$path".toHttpUrl().newBuilder().apply { q.forEach { addQueryParameter(it.first, it.second) } }.build()
            Http.newCall(Request.Builder().url(url).header("User-Agent", "Melodify").build()).execute().use { r ->
                if (r.code == 404) return null
                if (!r.isSuccessful) throw IOException("lrclib answered ${r.code}")
                return r.body!!.string()
            }
        }

        private fun JsonObject.s(k: String) = (this[k] as? JsonPrimitive)?.contentOrNull.orEmpty()
        private fun toLyrics(o: JsonObject) =
            Lyrics(parseLrc(o.s("syncedLyrics")), o.s("plainLyrics"), (o["instrumental"] as? JsonPrimitive)?.booleanOrNull == true)

        fun fetch(title: String, artist: String, duration: Double): Lyrics? {
            val exact = buildList {
                add("track_name" to title)
                add("artist_name" to artist)
                if (duration > 0) add("duration" to Math.round(duration).toString())
            }
            request("get", *exact.toTypedArray())?.let { body ->
                (Json.parseToJsonElement(body) as? JsonObject)?.let(::toLyrics)?.takeIf { !it.empty }?.let { return it }
            }
            val searches = listOf(arrayOf("track_name" to title, "artist_name" to artist), arrayOf("q" to "$artist $title"))
            for (q in searches) {
                val list = request("search", *q)?.let { Json.parseToJsonElement(it) as? JsonArray } ?: continue
                val best = list.take(15).mapNotNull { e ->
                    val o = e as? JsonObject ?: return@mapNotNull null
                    // the free text search also returns other songs
                    if (norm(cleanTitle(o.s("trackName"))) != norm(cleanTitle(title))) return@mapNotNull null
                    val l = toLyrics(o).takeIf { !it.empty } ?: return@mapNotNull null
                    val d = (o["duration"] as? JsonPrimitive)?.doubleOrNull ?: 0.0
                    val off = if (duration > 0 && d > 0) abs(d - duration) else 0.0
                    // timing of a version with another length does not fit
                    val fit = if (off > 15 && l.synced.isNotEmpty()) Lyrics(plain = l.plain.ifEmpty { l.synced.joinToString("\n") { it.text } }) else l
                    fit to (if (fit.synced.isNotEmpty()) 50 else 0) - off
                }.maxByOrNull { it.second }
                if (best != null) return best.first
            }
            return null
        }
    }
}
