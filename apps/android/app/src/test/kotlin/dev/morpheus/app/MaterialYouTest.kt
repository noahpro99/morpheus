package dev.morpheus.app

import dev.morpheus.app.ui.MaterialYou
import org.junit.Assert.assertEquals
import org.junit.Test

/** #968: Dark (the app's own look) until a look is picked, on every Android version, whatever the system's light or dark is; a choice the person made is kept. */
class MaterialYouTest {
    @Test fun off_until_a_look_is_picked_from_api_31_too() {
        assertEquals(false, MaterialYou.resolve(null, 31))
        assertEquals(false, MaterialYou.resolve(null, 34))
    }

    @Test fun off_by_default_before_api_31() {
        assertEquals(false, MaterialYou.resolve(null, 30))
        assertEquals(false, MaterialYou.resolve(null, 26))
    }

    @Test fun an_explicit_choice_is_kept() {
        assertEquals(false, MaterialYou.resolve(false, 34))
        assertEquals(true, MaterialYou.resolve(true, 34))
    }
}
