package dev.morpheus.app

import dev.morpheus.app.ui.NTFY_OBTAINIUM_URI
import dev.morpheus.app.ui.RECOMMENDED
import dev.morpheus.app.ui.SUNUP
import dev.morpheus.app.ui.SUNUP_APK_URL
import dev.morpheus.app.ui.SUNUP_FDROID_URI
import dev.morpheus.app.ui.SUNUP_FDROID_URL
import dev.morpheus.app.ui.SUNUP_OBTAINIUM_URI
import dev.morpheus.app.ui.SUNUP_RELEASES_URL
import dev.morpheus.app.ui.SUNUP_REPO_URL
import dev.morpheus.app.ui.pushProviders
import dev.morpheus.app.ui.shouldShowPushSetup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Push setup onboarding (#685): the warning rule and the Sunup / Obtainium / F-Droid options. */
class PushSetupTest {
    @Test
    fun warningShowsOnlyWhenSignedInWithoutADistributorAndNotDismissed() {
        // The truth table of shouldShowPushSetup(signedIn, hasDistributor).
    // dismissed no longer controls visibility: the banner stays while signed in and without a distributor.
        assertTrue(shouldShowPushSetup(signedIn = true, hasDistributor = false, dismissed = false))
        assertFalse("not signed in", shouldShowPushSetup(signedIn = false, hasDistributor = false, dismissed = false))
        assertFalse("a distributor app is installed", shouldShowPushSetup(signedIn = true, hasDistributor = true, dismissed = false))
        assertTrue("dismissed no longer matters (banner stays until distributor is present)",
            shouldShowPushSetup(signedIn = true, hasDistributor = false, dismissed = true))
        assertFalse("not signed in, has distributor, dismissed", shouldShowPushSetup(signedIn = false, hasDistributor = true, dismissed = true))
    }

    @Test
    fun sunupIsTheDefaultRecommendation() {
        assertEquals("Sunup", RECOMMENDED.name)
        assertEquals("sunup", RECOMMENDED.id)
        assertTrue(RECOMMENDED.recommended)
        assertEquals(RECOMMENDED, pushProviders().first())
        // Sunup is also offered as-is.
        assertEquals(RECOMMENDED, SUNUP)
    }

    @Test
    fun oneClickAddSunupToObtainium() {
        assertEquals("obtainium://add/https://codeberg.org/Sunup/android", SUNUP_OBTAINIUM_URI)
        assertEquals("https://codeberg.org/Sunup/android", SUNUP_REPO_URL)
        // Fallback when no app-store app is installed to take it.
        assertEquals("https://codeberg.org/Sunup/android/releases", SUNUP_RELEASES_URL)
        assertEquals(SUNUP_OBTAINIUM_URI, SUNUP.obtainiumUri)
    }

    @Test
    fun fdroidAndDirectApkOptions() {
        assertEquals("fdroid.app:org.unifiedpush.distributor.sunup", SUNUP_FDROID_URI)
        assertEquals("https://f-droid.org/packages/org.unifiedpush.distributor.sunup/", SUNUP_FDROID_URL)
        assertEquals("https://codeberg.org/Sunup/android/releases/latest", SUNUP_APK_URL)
        assertEquals(SUNUP_FDROID_URL, SUNUP.fdroidUrl)
        assertEquals(SUNUP_FDROID_URI, SUNUP.fdroidUri)
        assertEquals(SUNUP_APK_URL, SUNUP.apkUrl)
    }

    @Test
    fun otherPushProvidersIncludeNtfy() {
        val ntfy = pushProviders().first { it.id == "ntfy" }
        assertEquals("obtainium://add/https://github.com/binwiederhier/ntfy-android", NTFY_OBTAINIUM_URI)
        assertEquals(NTFY_OBTAINIUM_URI, ntfy.obtainiumUri)
        assertFalse(ntfy.recommended)
    }
}
