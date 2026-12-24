package com.justmrkoala.melodify.core

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import okhttp3.Request
import java.io.File
import java.io.IOException
import kotlin.math.max
import kotlin.math.min

object Artwork {
    /** Downloads the first cover that works, saves it square. Returns its main colour. */
    fun save(urls: List<String>, out: File): Int? {
        for (url in urls.filter { it.isNotEmpty() }) {
            val bytes = try {
                Http.newCall(Request.Builder().url(url).build()).execute().use { if (it.isSuccessful) it.body!!.bytes() else null }
            } catch (_: IOException) {
                null
            } ?: continue
            save(bytes, out)?.let { return it }
        }
        return null
    }

    fun save(bytes: ByteArray, out: File): Int? {
        val bmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return null
        // YouTube answers with a small grey picture for missing sizes
        if (bmp.width < 200) return null
        val side = min(bmp.width, bmp.height)
        val square = Bitmap.createBitmap(bmp, (bmp.width - side) / 2, (bmp.height - side) / 2, side, side)
        val scaled = if (side > 720) Bitmap.createScaledBitmap(square, 720, 720, true) else square
        out.outputStream().use { scaled.compress(Bitmap.CompressFormat.JPEG, 90, it) }
        return dominant(scaled)
    }

    /** Average colour that favours saturated pixels, kept dark enough for white text. */
    private fun dominant(bmp: Bitmap): Int {
        val s = Bitmap.createScaledBitmap(bmp, 24, 24, true)
        var r = 0f; var g = 0f; var b = 0f; var sum = 0f
        for (y in 0 until 24) for (x in 0 until 24) {
            val p = s.getPixel(x, y)
            val pr = Color.red(p) / 255f; val pg = Color.green(p) / 255f; val pb = Color.blue(p) / 255f
            val hi = max(pr, max(pg, pb)); val lo = min(pr, min(pg, pb))
            val sat = if (hi > 0) (hi - lo) / hi else 0f
            val w = 0.05f + sat * sat * (0.3f + hi)
            r += pr * w; g += pg * w; b += pb * w; sum += w
        }
        val hsv = FloatArray(3)
        Color.colorToHSV(Color.rgb((r / sum * 255).toInt(), (g / sum * 255).toInt(), (b / sum * 255).toInt()), hsv)
        hsv[1] = hsv[1].coerceIn(0f, 0.85f)
        hsv[2] = hsv[2].coerceIn(0.32f, 0.5f)
        return Color.HSVToColor(hsv)
    }
}
