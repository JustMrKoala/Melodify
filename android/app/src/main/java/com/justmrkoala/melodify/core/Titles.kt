package com.justmrkoala.melodify.core

/** Title cleaning and small text helpers, the same rules as the desktop app. */
private val NOISE = listOf(
    "official", "video", "audio", "lyric", "visualizer", "visualiser", "hd", "hq", "4k", "mv", "m/v", "explicit",
    "clean", "remaster", "color coded", "performance video", "out now", "full song", "letra", "legendado", "tiktok",
    "sped up", "slowed",
)
private val KEEP = listOf("remix", "live", "acoustic", "feat", "ft.", "edit", "version", "cover", "sped up", "slowed")

/** Removes YouTube noise such as "(Official Video)" but keeps "(Remix)" or "(Live)". */
fun cleanTitle(title: String): String {
    val noTags = Regex("""[(\[\u3010]([^)\]\u3011]*)[)\]\u3011]""").replace(title) { m ->
        val inner = m.groupValues[1].lowercase()
        val keep = KEEP.any { it in inner } && "official" !in inner
        if (NOISE.any { it in inner } && !keep) "" else m.value
    }
    val bar = noTags.indexOf(" | ")
    val cut = if (bar > 0 && NOISE.any { it in noTags.substring(bar).lowercase() }) noTags.substring(0, bar) else noTags
    val out = cut.trim().replace(Regex("""\s+"""), " ").trim('-', '|', '\u2013', '\u2014', ' ')
    return out.ifEmpty { title.trim() }
}

fun cleanChannel(channel: String): String {
    var c = channel.trim()
    for (s in listOf(" - Topic", "VEVO", "Vevo", " Official", " official")) if (c.length > s.length) c = c.removeSuffix(s)
    return c.trim()
}

/** Splits "Artist - Title (Official Video)"; falls back to the channel as artist. */
fun splitArtistTitle(raw: String, channel: String): Pair<String, String> {
    val t = cleanTitle(raw)
    for (sep in listOf(" - ", " \u2013 ", " \u2014 ", " ~ ")) {
        val i = t.indexOf(sep)
        if (i in 1..60) {
            val title = t.substring(i + sep.length).trim()
            if (title.isNotEmpty()) return t.substring(0, i).trim() to title
        }
    }
    return cleanChannel(channel).ifEmpty { "Unknown artist" } to t
}

/** Lower case letters and digits only, for comparing names. */
fun norm(s: String): String = s.filter { it.isLetterOrDigit() }.lowercase()

fun fmtTime(secs: Double): String {
    val s = if (secs.isFinite() && secs > 0) secs.toLong() else 0L
    return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s % 3600 / 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}

fun compactCount(n: Long): String {
    fun f(v: Double, u: String) = (if (v >= 100) "%.0f" else "%.1f").format(java.util.Locale.US, v).removeSuffix(".0") + u
    return when {
        n >= 1_000_000_000 -> f(n / 1e9, "B")
        n >= 1_000_000 -> f(n / 1e6, "M")
        n >= 1_000 -> f(n / 1e3, "K")
        else -> n.toString()
    }
}

/** Words that mark a remake of a song rather than the song itself. */
private val REMAKES = listOf(
    "slowed", "sped up", "speed up", "nightcore", "reverb", "8d", "karaoke", "cover", "instrumental", "piano version",
    "1 hour", "tiktok", "bass boosted", "lofi",
)

/** Songs matching the search first; remakes only when the search asks for them. */
fun rankSongs(songs: List<Remote>, query: String): List<Remote> {
    val q = query.lowercase()
    val words = q.split(Regex("""\s+""")).filter { it.isNotEmpty() }
    val asksRemake = REMAKES.any { it in q }
    return songs.withIndex().sortedByDescending { (i, r) ->
        val t = r.title.lowercase()
        val a = r.artist.lowercase()
        var s = words.count { it in t || it in a } * 10
        if (!asksRemake && REMAKES.any { it in t || it in a }) s -= 60
        s += Math.log10(maxOf(r.plays, 1L).toDouble()).toInt().coerceAtMost(10)
        s - i * 2
    }.map { it.value }
}
