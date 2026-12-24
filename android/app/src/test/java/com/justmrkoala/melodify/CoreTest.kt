package com.justmrkoala.melodify

import com.justmrkoala.melodify.core.*
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

class CoreTest {
    @Test fun titles() {
        assertEquals("Daft Punk" to "Get Lucky", splitArtistTitle("Daft Punk - Get Lucky (Official Video)", "DaftPunkVEVO"))
        assertEquals("Stateside (Remix)", cleanTitle("Stateside (Remix) [Official Audio]"))
        assertEquals("DaftPunk" to "Around the World", splitArtistTitle("Around the World", "DaftPunkVEVO"))
    }

    @Test fun lrc() {
        val l = Lyrics(parseLrc("[00:01.50] hello\n[00:03.00][00:10.00] again"))
        assertEquals(3, l.synced.size)
        assertEquals(-1, l.lineAt(0.5))
        assertEquals(2, l.lineAt(11.0))
    }

    @Test fun remakesGoDown() {
        val list = listOf(
            Remote("a", "505 (slowed + reverb)", "someone", plays = 4500),
            Remote("b", "505", "Arctic Monkeys", plays = 1_300_000_000),
        )
        assertEquals("b", rankSongs(list, "505").first().id)
        assertEquals("a", rankSongs(list, "505 slowed").first().id)
    }

    @Test fun links() {
        assertTrue(YtMusic.looksLikeUrl("https://youtu.be/qU9mHegkTc4?si=x"))
        assertFalse(YtMusic.looksLikeUrl("youth of today"))
        assertEquals("qU9mHegkTc4", YtMusic.videoId("https://youtu.be/qU9mHegkTc4?si=x"))
        assertEquals("qU9mHegkTc4", YtMusic.videoId("https://music.youtube.com/watch?v=qU9mHegkTc4&list=RDx"))
    }

    /** Real lookups; run with MELODIFY_ONLINE=1. */
    @Test fun online() {
        assumeTrue(System.getenv("MELODIFY_ONLINE") == "1")
        assertEquals("Arctic Monkeys", YtMusic.songs("505").first().artist)
        val v = YtMusic.videos("505 arctic monkeys")
        println(v.take(3)); assertTrue(v.isNotEmpty())
        val p = YtMusic.artistPage("arctic monkeys")
        println(p.artist); assertTrue(p.songs.size >= 20 && p.songs.all { it.duration > 0 })
        println(YtMusic.resolve("https://youtu.be/qU9mHegkTc4"))
        val (name, songs) = YtMusic.resolve("https://www.youtube.com/playlist?list=OLAK5uy_kpV5ndrKg5gR5DI4bj1SsqLBGsgBUOC4A")
        println("$name ${songs.size}"); assertTrue(songs.size > 20)
        val l = LyricsRepo.fetch("505", "Arctic Monkeys", 254.0)!!
        println(l.synced.take(2)); assertTrue(l.synced.isNotEmpty())
    }
}
