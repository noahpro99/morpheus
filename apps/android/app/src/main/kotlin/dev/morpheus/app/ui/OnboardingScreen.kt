package dev.morpheus.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.morpheus.app.AppModel
import dev.morpheus.app.sentence
import uniffi.morpheus_ffi.OnboardingStep

/**
 * The first-run setup (#934): a short, skippable flow after the first sign-in on a device, over the lists. Each step
 * draws the rows Settings already has (theme tiles, the layout toggles and zoom, the profile picture and name, the
 * notification switches); the steps and the "seen" mark are Rust's (`view_model::onboarding`). It rests at the bottom
 * (#868, #896): the step's name is the first section header inside the bottom-first content, its rows rest above the
 * progress dots and Set up later, and the buttons sit just above the navigation bar in the thumb's reach. Back goes a
 * step back (and closes on the first), as the back key does.
 */
@Composable
fun OnboardingScreen(app: AppModel) {
    val step by app.onboarding.collectAsState()
    val current = step ?: return
    val steps = remember { app.morpheus.onboardingSteps() }
    val at = steps.indexOf(current).coerceAtLeast(0)
    val last = at == steps.lastIndex
    val language by app.language.collectAsState()
    val look by app.appearance.collectAsState()
    val t: (String) -> String = remember(language) { { app.t(it) } }
    var problem by remember { mutableStateOf<String?>(null) }
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current

    fun attempt(block: () -> Unit) {
        try {
            problem = null
            block()
        } catch (e: Exception) {
            problem = e.sentence()
        }
    }
    LaunchedEffect(problem) { problem?.let { Toasts.say(it, "onboarding-error", long = true) } }
    androidx.activity.compose.BackHandler {
        if (current in steps.drop(1)) app.onboardingBack() else app.finishOnboarding()
    }

    Surface(Modifier.fillMaxSize().testTag("onboarding"), color = MaterialTheme.colorScheme.background) {
        Column(Modifier.fillMaxSize()) {
            // The step's own rows, resting at the bottom near the thumb: the same groups Settings shows, under the
            // step's name as the content's first section header (no title bar, #896).
            val key = when (current) {
                OnboardingStep.THEME -> "theme"
                OnboardingStep.LAYOUT -> "layout"
                OnboardingStep.PROFILE -> "profile"
                OnboardingStep.NOTIFICATIONS -> "notifications"
            }
            Box(Modifier.weight(1f).fillMaxWidth().testTag("onboarding-step-$key")) {
                BottomFirst("onboarding-body", contentPadding = PaddingValues(top = Space.lg, bottom = Space.lg)) {
                    // Each step shows its name once: the theme group's own header already is the step's name; the other
                    // steps draw the step heading here and their rows drop any group header repeating it.
                    if (current != OnboardingStep.THEME) {
                        SettingsTitle(app.morpheus.onboardingTitle(current), Modifier.testTag("onboarding-step-name"))
                    }
                    when (current) {
                        OnboardingStep.THEME -> ThemeSettings(app, t, look, ::attempt, share = false)
                        OnboardingStep.LAYOUT -> LayoutSettings(app, t, ::attempt, onboarding = true)
                        OnboardingStep.PROFILE -> ProfileSettings(app, t, say = { text, tag -> Toasts.say(text, tag, long = tag == "settings-error") }, onboarding = true)
                        OnboardingStep.NOTIFICATIONS -> NotificationSettings(app, t, ::attempt, onboarding = true)
                    }
                }
            }
            // The flow's name, how far along it is (one dot per step, the one on screen filled) and Set up later, in
            // the thumb's reach just above the step buttons.
            Row(
                Modifier.fillMaxWidth().padding(start = Space.lg, end = Space.sm, top = Space.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(t("Set up Morpheus"), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.testTag("onboarding-title"))
                    Row(Modifier.padding(top = Space.xs), verticalAlignment = Alignment.CenterVertically) {
                        for ((index, _) in steps.withIndex()) {
                            val here = index == at
                            Surface(
                                modifier = Modifier.padding(horizontal = Space.xs)
                                    .size(if (here) 12.dp else 8.dp)
                                    .testTag("onboarding-dot-$index")
                                    .semantics { selected = here },
                                shape = CircleShape,
                                color = if (here) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
                            ) {}
                        }
                    }
                }
                SettingsButton(t("Set up later"), "onboarding-skip", { app.finishOnboarding() }, kind = SettingsButtonKind.Text, gutter = false)
            }
            // The step's own buttons at the foot, clear of the navigation bar, in the thumb's reach.
            Row(
                Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = Space.lg, vertical = Space.md),
                horizontalArrangement = Arrangement.spacedBy(Space.sm),
            ) {
                if (at > 0) {
                    SettingsButton(
                        t("Back"), "onboarding-back",
                        onClick = { focus.clearFocus(true); keyboard?.hide(); app.onboardingBack() },
                        modifier = Modifier.weight(1f), kind = SettingsButtonKind.Outlined, gutter = false,
                    )
                }
                SettingsButton(
                    t(if (last) "Done" else "Next"), "onboarding-next",
                    onClick = { focus.clearFocus(true); keyboard?.hide(); app.onboardingNext() },
                    modifier = Modifier.weight(1f), kind = SettingsButtonKind.Filled, gutter = false,
                )
            }
        }
    }
}
