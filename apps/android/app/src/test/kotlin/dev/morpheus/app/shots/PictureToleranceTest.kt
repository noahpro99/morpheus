package dev.morpheus.app.shots

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The tolerance for rendering noise (a few pixels) still fails a real change: an icon moved 1 dp, a colour changed. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34])
class PictureToleranceTest {
    private val picture: Bitmap = BitmapFactory.decodeFile("src/test/screenshots/channel-list-dark.png")

    private fun copy(): Bitmap = picture.copy(Bitmap.Config.ARGB_8888, true)

    private fun differing(other: Bitmap): Int {
        var n = 0
        for (y in 0 until picture.height) for (x in 0 until picture.width) if (picture.getPixel(x, y) != other.getPixel(x, y)) n++
        return n
    }

    private fun limit() = (PictureTolerance.CHANGE * picture.width * picture.height).toInt()

    @Test
    fun a_few_pixels_of_noise_pass() {
        val noisy = copy()
        noisy.setPixel(10, 10, 0xff123456.toInt())
        noisy.setPixel(11, 10, 0xff123456.toInt())
        println("PIXELS noise=${differing(noisy)} limit=${limit()}")
        assertTrue(differing(noisy) <= limit())
    }

    @Test
    fun an_icon_moved_by_one_dp_fails() {
        // The first channel row's # and name (at 2.75 px per dp the shift is three pixels).
        val moved = copy()
        for (y in 220..300) for (x in 40..300) moved.setPixel(x + 3, y, picture.getPixel(x, y))
        println("PIXELS shift=${differing(moved)} limit=${limit()}")
        assertTrue("${differing(moved)} pixels differ, over ${limit()}", differing(moved) > limit())
    }

    @Test
    fun a_changed_colour_fails() {
        // A badge a shade off.
        val tinted = copy()
        val background = picture.getPixel(2, 2)
        for (y in 240..300) for (x in 700..790) if (picture.getPixel(x, y) != background) tinted.setPixel(x, y, picture.getPixel(x, y) xor 0x00101010)
        println("PIXELS colour=${differing(tinted)} limit=${limit()}")
        assertTrue("${differing(tinted)} pixels differ, over ${limit()}", differing(tinted) > limit())
    }
}
