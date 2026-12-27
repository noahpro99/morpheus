package dev.morpheus.app.ui

import androidx.compose.material3.Surface
import android.app.Dialog
import android.content.ContextWrapper
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.Window
import androidx.activity.BackEventCompat
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetDefaults
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.RadioButton
import androidx.compose.material3.SheetState
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.contentColorFor
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.DialogWindowProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.roundToInt

// The Material 3 pieces every screen is built from (#404): list rows, the three selection controls, the toast, the confirm dialog.
// Their colours are the MaterialTheme's, which is the app's own theme (or Material You) with every on-colour picked by contrast.

/** The colours of a row on the screen's surface: nothing behind it (or the raised surface while it is the one open), text and icons that read. */
@Composable
internal fun rowColours(danger: Boolean, selected: Boolean, quiet: Boolean = false) = ListItemDefaults.colors(
    // Inside a settings group the row is one part of the group's container (#838); selected, it is raised above it.
    containerColor = when {
        selected -> MaterialTheme.colorScheme.surfaceContainerHigh
        LocalSettingsGroup.current != null -> MaterialTheme.colorScheme.surfaceContainer
        else -> Color.Transparent
    },
    headlineColor = if (danger) MaterialTheme.colorScheme.error else if (quiet) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface,
    leadingIconColor = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
    trailingIconColor = MaterialTheme.colorScheme.onSurfaceVariant,
    supportingColor = MaterialTheme.colorScheme.onSurfaceVariant,
    overlineColor = MaterialTheme.colorScheme.onSurfaceVariant,
)

/** Where the rows of a [SettingsGroup] are drawn, so each can tell whether it is the group's first or last (#838). */
@Stable
private class SettingsGroupBounds {
    var area: androidx.compose.ui.geometry.Rect? by mutableStateOf(null)
}

private val LocalSettingsGroup = staticCompositionLocalOf<SettingsGroupBounds?> { null }

/** The group's corners at its ends, and the small ones where a row meets the row above or below (Material 3's settings list). */
private val SettingsGroupCorner = Radius.sheet
private val SettingsGroupInnerCorner = Space.xs

/** The settings section a search hit opened (its `SettingsGroup` tag), or null: that section brings itself into view (#882). */
class SettingsAnchor(val tag: String?) { var claimed = false }
val LocalSettingsAnchor = staticCompositionLocalOf { SettingsAnchor(null) }

/**
 * A settings section, drawn as Android 12+ settings draw them (#838): its heading above one rounded container of rows, the
 * first row's top corners and the last row's bottom corners large (24 dp), the rows between small (4 dp), 2 dp apart, a
 * single row rounded all round. It sits 16 dp in from the screen's edges, its heading 12 dp below the section above (plus the
 * page's own gap). `tag` names the container, which the Android rule and the e2e test check.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SettingsGroup(title: String?, tag: String, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val bounds = remember { SettingsGroupBounds() }
    // The section a settings search opened (#882) brings itself into view once the page has laid out, so a tall page shows it.
    val anchor = LocalSettingsAnchor.current
    val anchored = anchor.tag == tag
    if (anchored) anchor.claimed = true
    val bring = remember { androidx.compose.foundation.relocation.BringIntoViewRequester() }
    if (anchored) androidx.compose.runtime.LaunchedEffect(tag) {
        androidx.compose.runtime.withFrameNanos { }
        androidx.compose.runtime.withFrameNanos { }
        bring.bringIntoView()
    }
    Column(modifier.fillMaxWidth().padding(horizontal = Space.lg).then(if (anchored) Modifier.bringIntoViewRequester(bring) else Modifier)) {
        if (title != null) {
            Text(
                title,
                Modifier.padding(start = Space.xs, top = Space.md, bottom = Space.sm).testTag("settings-section-title-$tag"),
                style = MaterialTheme.typography.titleSmall,
                color = readable(MaterialTheme.colorScheme.primary, MaterialTheme.colorScheme.surface),
            )
        } else {
            Box(Modifier.padding(top = Space.md))
        }
        CompositionLocalProvider(LocalSettingsGroup provides bounds) {
            Column(
                Modifier.fillMaxWidth().onGloballyPositioned { bounds.area = it.boundsInRoot() }.testTag("settings-section-$tag"),
                verticalArrangement = Arrangement.spacedBy(SettingsGroupGap),
            ) { content() }
        }
    }
}

/** The 2 dp the rows of a settings group leave between each other (a hairline of the page's surface shows through). */
private val SettingsGroupGap = 2.dp

/**
 * A settings row's shape inside its [SettingsGroup] (#838): its corners follow its place — the group's large radius at the
 * section's top and bottom, the small one against the row above or below — and the row reports that radius to the bridge
 * (`cornerDp`), so the e2e test and the concentric rule read what is drawn. A row outside a group is untouched.
 */
@Composable
internal fun Modifier.settingsRow(): Modifier {
    val group = LocalSettingsGroup.current ?: return this
    var here by remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
    val area = group.area
    val first = area != null && here != null && kotlin.math.abs(here!!.top - area.top) < 1f
    val last = area != null && here != null && kotlin.math.abs(here!!.bottom - area.bottom) < 1f
    val top = if (first) SettingsGroupCorner else SettingsGroupInnerCorner
    val bottom = if (last) SettingsGroupCorner else SettingsGroupInnerCorner
    return this
        .clip(androidx.compose.foundation.shape.RoundedCornerShape(topStart = top, topEnd = top, bottomStart = bottom, bottomEnd = bottom))
        .semantics { cornerDp = if (first || last) SettingsGroupCorner.value else SettingsGroupInnerCorner.value }
        .onGloballyPositioned { here = it.boundsInRoot() }
}

/**
 * A list row: a Material 3 ListItem (headline, supporting line, leading and trailing slots) that takes a tap and a long press
 * with a ripple. `tag` is the test tag of the whole row.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun ListRow(
    headline: String,
    tag: String,
    modifier: Modifier = Modifier,
    supporting: String? = null,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    danger: Boolean = false,
    selected: Boolean = false,
    enabled: Boolean = true,
    /** Bold: a row with news. */
    strong: Boolean = false,
    /** The secondary text colour: a row that is read already. */
    quiet: Boolean = false,
    /** How many lines the supporting text may take before it is cut. */
    supportingLines: Int = 2,
    /** Small text above the headline (a room name over a sender). */
    overline: String? = null,
    /** Content under the supporting text (an invitation's buttons). */
    below: (@Composable () -> Unit)? = null,
    /** How many lines the headline may take before it is cut. */
    headlineLines: Int = 1,
    /** A word to mark in the headline (a search's match): every occurrence takes the primary colour in a highlighted patch (#891). */
    highlight: String? = null,
    /** The test tag of the headline text alone, where a test measures where a row's text starts (not the whole row). */
    headlineTag: String? = null,
    onLongClick: (() -> Unit)? = null,
    onClick: (() -> Unit)? = null,
) {
    // The headline with the search's match marked (nothing when there is no match): the excerpt keeps the match visible (#891).
    val markInk = MaterialTheme.colorScheme.onPrimaryContainer
    val markFill = MaterialTheme.colorScheme.primaryContainer
    val marked = remember(headline, highlight, markInk, markFill) {
        val word = highlight?.trim().orEmpty()
        if (word.isEmpty()) null else androidx.compose.ui.text.buildAnnotatedString {
            append(headline)
            var from = 0
            while (from < headline.length) {
                val at = headline.indexOf(word, from, ignoreCase = true)
                if (at < 0) break
                addStyle(
                    androidx.compose.ui.text.SpanStyle(
                        color = markInk,
                        background = markFill,
                        fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold,
                    ),
                    at,
                    at + word.length,
                )
                from = at + word.length
            }
        }
    }
    val headlineModifier = if (headlineTag != null) Modifier.testTag(headlineTag) else Modifier
    ListItem(
        headlineContent = {
            if (marked != null) Text(marked, headlineModifier, maxLines = headlineLines, overflow = TextOverflow.Ellipsis, fontWeight = if (strong) androidx.compose.ui.text.font.FontWeight.Bold else null)
            else Text(headline, headlineModifier, maxLines = headlineLines, overflow = TextOverflow.Ellipsis, fontWeight = if (strong) androidx.compose.ui.text.font.FontWeight.Bold else null)
        },
        modifier = modifier
            .fillMaxWidth()
            // The row's rounded shape before its click: the press ripple is clipped to the row's corners, not drawn square.
            .settingsRow()
            .then(
                if (onClick != null || onLongClick != null) {
                    Modifier.combinedClickable(enabled = enabled, role = Role.Button, onLongClick = onLongClick, onClick = onClick ?: {})
                } else Modifier,
            )
            .testTag(tag),
        overlineContent = overline?.let { { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis) } },
        supportingContent = if (supporting == null && below == null) null else ({
            Column {
                if (supporting != null) Text(supporting, maxLines = supportingLines, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
                below?.invoke()
            }
        }),
        leadingContent = leading,
        trailingContent = trailing,
        colors = rowColours(danger, selected, quiet),
    )
}

/** One of several choices (a language, a mode): a radio button on a row that takes the tap. */
@Composable
fun ChoiceRow(label: String, chosen: Boolean, tag: String, modifier: Modifier = Modifier, supporting: String? = null, onPick: () -> Unit) {
    ListItem(
        headlineContent = { Text(label) },
        modifier = modifier.fillMaxWidth().settingsRow().selectable(selected = chosen, role = Role.RadioButton, onClick = onPick).testTag(tag),
        supportingContent = supporting?.let { { Text(it) } },
        leadingContent = { RadioButton(selected = chosen, onClick = null) },
        colors = rowColours(false, false),
    )
}

/** A setting that is on or off: a switch on a row that takes the tap. */
@Composable
fun ToggleRow(label: String, checked: Boolean, tag: String, modifier: Modifier = Modifier, supporting: String? = null, onToggle: (Boolean) -> Unit) {
    ListItem(
        headlineContent = { Text(label) },
        modifier = modifier.fillMaxWidth().settingsRow().toggleable(value = checked, role = Role.Switch, onValueChange = onToggle).testTag(tag),
        supportingContent = supporting?.let { { Text(it) } },
        trailingContent = { Switch(checked = checked, onCheckedChange = null, colors = SwitchDefaults.colors()) },
        colors = rowColours(false, false),
    )
}

/**
 * The frame of a settings row that holds a control (a slider, a level) and so is drawn by hand: a surface on the group's container
 * colour with the group's corners, the label and its reading on one line and `below` under them. (Not a ListItem: that merges what
 * is in it into one node, and the reading and the control are tagged apart.)
 */
@Composable
private fun ControlRow(label: String, valueText: String, tag: String, valueTag: String, modifier: Modifier = Modifier, below: @Composable ColumnScope.() -> Unit) {
    val colours = rowColours(false, false)
    androidx.compose.material3.Surface(modifier.fillMaxWidth().settingsRow().testTag(tag), color = colours.containerColor) {
        Column(Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.md), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.lg)) {
                Text(label, Modifier.weight(1f), color = colours.headlineColor, style = MaterialTheme.typography.bodyLarge)
                Text(valueText, Modifier.testTag(valueTag), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            below()
        }
    }
}

/**
 * A slider as a row of a [SettingsGroup] (#879): the label and its current value on one line, the Material 3 slider under them, on
 * the group's container colour and corners. `tag` is the slider's, `valueTag` the value's; the row is `$tag-row`.
 */
@Composable
fun SettingsSlider(
    label: String,
    value: Float,
    onChange: (Float) -> Unit,
    range: ClosedFloatingPointRange<Float>,
    valueText: String,
    tag: String,
    valueTag: String,
    modifier: Modifier = Modifier,
    onFinished: (() -> Unit)? = null,
) {
    ControlRow(label, valueText, "$tag-row", valueTag, modifier) {
        androidx.compose.material3.Slider(value, onChange, Modifier.fillMaxWidth().testTag(tag), valueRange = range, onValueChangeFinished = onFinished)
    }
}

/**
 * A live level as a row of a [SettingsGroup] (#879): the label and the reading, Material 3's linear progress indicator under them
 * (and, when `marker` is given, a thin line where a threshold sits); `muted` greys the fill (below the threshold). The row is `tag`,
 * the reading `valueTag`.
 */
@Composable
fun SettingsMeter(
    label: String,
    progress: Float,
    valueText: String,
    tag: String,
    valueTag: String,
    modifier: Modifier = Modifier,
    supporting: String? = null,
    marker: Float? = null,
    muted: Boolean = false,
) {
    ControlRow(label, valueText, tag, valueTag, modifier) {
        Box(Modifier.fillMaxWidth().padding(vertical = Space.sm)) {
            androidx.compose.material3.LinearProgressIndicator(
                progress = { progress.coerceIn(0f, 1f) },
                modifier = Modifier.fillMaxWidth().height(8.dp),
                color = if (muted) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.primary,
                trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                gapSize = 0.dp,
                drawStopIndicator = {},
            )
            if (marker != null) {
                Box(Modifier.fillMaxWidth(marker.coerceIn(0f, 1f)).height(8.dp), contentAlignment = Alignment.CenterEnd) {
                    Box(Modifier.width(2.dp).height(8.dp).background(MaterialTheme.colorScheme.onSurface))
                }
            }
        }
        if (supporting != null) Text(supporting, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}


/** An item picked among others, any number of them: a checkbox on a row that takes the tap. */
@Composable
fun CheckRow(label: String, checked: Boolean, tag: String, modifier: Modifier = Modifier, supporting: String? = null, leading: (@Composable () -> Unit)? = null, onToggle: (Boolean) -> Unit) {
    ListItem(
        headlineContent = { Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        modifier = modifier.fillMaxWidth().settingsRow().toggleable(value = checked, role = Role.Checkbox, onValueChange = onToggle).testTag(tag),
        supportingContent = supporting?.let { { Text(it) } },
        leadingContent = leading,
        trailingContent = { Checkbox(checked = checked, onCheckedChange = null) },
        colors = rowColours(false, false),
    )
}

/**
 * The app's toasts: a Material 3 Snackbar at the foot of the screen (Root's Scaffold hosts it). `tag` is the snackbar's test tag, so a
 * test (or a screen reader) finds what was said.
 */
object Toasts {
    val host = SnackbarHostState()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    @Volatile
    var tag: String = "toast"
        private set

    /** Say `text` (replacing what was on show). */
    fun say(text: String, tag: String = "toast", long: Boolean = false) {
        this.tag = tag
        scope.launch {
            host.currentSnackbarData?.dismiss()
            host.showSnackbar(text, duration = if (long) SnackbarDuration.Long else SnackbarDuration.Short)
        }
    }

    /**
     * Say `text` with an Undo button for a few seconds (#415). The caller has already made the thing look done: `onUndo` takes it back,
     * `onCommit` runs when the moment has passed (or another toast took the place), and the thing is done for good.
     */
    fun undoable(text: String, onUndo: () -> Unit, onCommit: () -> Unit, tag: String = "toast") {
        this.tag = tag
        scope.launch {
            host.currentSnackbarData?.dismiss()
            val seconds = uniffi.morpheus_ffi.undoSeconds().toLong()
            val result = kotlinx.coroutines.withTimeoutOrNull(seconds * 1000) {
                host.showSnackbar(text, actionLabel = t("Undo"), duration = SnackbarDuration.Indefinite)
            }
            if (result == androidx.compose.material3.SnackbarResult.ActionPerformed) onUndo() else onCommit()
        }
    }
}

@Composable
fun ToastHost(modifier: Modifier = Modifier) {
    SnackbarHost(Toasts.host, modifier) { data ->
        val action = data.visuals.actionLabel
        if (action == null) {
            Snackbar(data, Modifier.semantics(mergeDescendants = true) {}.testTag(Toasts.tag), shape = MaterialTheme.shapes.small)
        } else {
            // With an action the parts stay apart: the words, and a button a test (or a screen reader) can find.
            Snackbar(
                Modifier.testTag(Toasts.tag),
                shape = MaterialTheme.shapes.small,
                action = { TextButton({ data.performAction() }, Modifier.testTag("toast-action")) { Text(action) } },
            ) { Text(data.visuals.message, Modifier.testTag("toast-text")) }
        }
    }
}

/** A question with two answers: a Material 3 AlertDialog. The tags are the buttons' (and `dialog` the whole). */
@Composable
fun ConfirmDialog(
    title: String,
    text: String? = null,
    confirm: String,
    confirmTag: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    dismiss: String = t("Cancel"),
    danger: Boolean = false,
    content: (@Composable () -> Unit)? = null,
    confirmEnabled: Boolean = true,
    textTag: String? = null,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        modifier = Modifier.testTag("dialog"),
        title = { Text(title) },
        text = if (text != null || content != null) {
            {
                androidx.compose.foundation.layout.Column {
                    if (text != null) Text(text, if (textTag != null) Modifier.testTag(textTag) else Modifier, style = MaterialTheme.typography.bodyLarge)
                    content?.invoke()
                }
            }
        } else null,
        confirmButton = {
            TextButton(
                onConfirm,
                Modifier.testTag(confirmTag),
                enabled = confirmEnabled,
                colors = androidx.compose.material3.ButtonDefaults.textButtonColors(contentColor = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary),
            ) { Text(confirm) }
        },
        dismissButton = { TextButton(onDismiss, Modifier.testTag("dialog-cancel")) { Text(dismiss) } },
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        titleContentColor = MaterialTheme.colorScheme.onSurface,
        textContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** A screen: a Material 3 Scaffold with its top bar, on the surface colour. `tag` is the screen's test tag. `keyboardKept` says a
 *  chat keeps the keyboard's whole room as it leaves (#835): the app is laid out as if the keyboard were gone and the chat is given
 *  that room itself, bar and all, so the navigation bar's room must not be asked for again under it — the same frame the keyboard
 *  goes, or the chat grew by the bar mid-swipe (#908). */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun ScreenScaffold(tag: String, topBar: @Composable () -> Unit, modifier: Modifier = Modifier, keyboardKept: Boolean = false, content: @Composable (androidx.compose.foundation.layout.PaddingValues) -> Unit) {
    androidx.compose.material3.Scaffold(
        modifier.fillMaxSize().testTag(tag),
        topBar = topBar,
        containerColor = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
        // #863: the Scaffold's own surface runs to the screen's edges, under the transparent system bars, while its content keeps
        // clear of them: below the status bar (or the top bar, which takes that room itself) and above the navigation bar. With
        // the keyboard up the root has already lifted the app, so the navigation bar's room is not asked for again.
        contentWindowInsets = WindowInsets.statusBars.union(
            if (WindowInsets.isImeVisible || keyboardKept) WindowInsets(0) else WindowInsets.navigationBars,
        ),
        content = content,
    )
}

/**
 * The shared bottom-first body (#868, from the settings page #612 and short forms #697): every page, picker and short form rests its
 * content at the bottom of the screen, near the thumb, with the room above the first item so it can come down. A body that does not fit
 * scrolls; a short one sits low instead of floating at the top. A page with its own scroll (the settings page keeps a search hit's place)
 * passes its `state` and `reverse`, and `contentPadding` for the room above its first item.
 */
@Composable
fun BottomFirst(
    tag: String,
    modifier: Modifier = Modifier,
    state: androidx.compose.foundation.ScrollState = androidx.compose.foundation.rememberScrollState(),
    reverse: Boolean = false,
    contentPadding: androidx.compose.foundation.layout.PaddingValues = androidx.compose.foundation.layout.PaddingValues(0.dp),
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier.fillMaxSize().stretch(state).verticalScroll(state, reverseScrolling = reverse).testTag(tag).padding(contentPadding),
        verticalArrangement = Arrangement.spacedBy(Space.md, Alignment.Bottom),
        content = content,
    )
}

/**
 * The same for a list of choices: it fills upward from the bottom (`Alignment.Bottom`). `reverse` makes a list that scrolls start at its
 * last item, for a list whose newest entry belongs at the bottom.
 */
@Composable
fun BottomFirstList(
    tag: String,
    state: androidx.compose.foundation.lazy.LazyListState,
    modifier: Modifier = Modifier,
    reverse: Boolean = false,
    spacing: Dp = Space.md,
    contentPadding: androidx.compose.foundation.layout.PaddingValues = androidx.compose.foundation.layout.PaddingValues(0.dp),
    content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit,
) {
    androidx.compose.foundation.lazy.LazyColumn(
        modifier.stretch(state).fillMaxSize().testTag(tag),
        state = state,
        reverseLayout = reverse,
        verticalArrangement = Arrangement.spacedBy(spacing, Alignment.Bottom),
        contentPadding = contentPadding,
        content = content,
    )
}


/**
 * A Material 3 search bar: the docked bar (a pill 56 dp tall in the surface container colour) with a search icon, a clear button
 * while there is text, and a hint, its colours read against the bar's fill (#266). Used wherever the phone searches.
 */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun SearchField(
    query: String, onQuery: (String) -> Unit, hint: String, tag: String, modifier: Modifier = Modifier,
    focus: androidx.compose.ui.focus.FocusRequester? = null, trailing: (@Composable () -> Unit)? = null,
    /** The keyboard's action key (#514). */
    onSearch: () -> Unit = {},
) {
    val scheme = MaterialTheme.colorScheme
    val fill = ComposerColours.fill(scheme)
    val ink = ComposerColours.text(scheme)
    val muted = ComposerColours.hint(scheme)
    // Material 3 pads its leading and trailing slots by its own amounts: each icon is moved until its centre is on its end cap's centre, R (half the
    // pill's height) from the pill's end (the concentric rule, #776), whatever the slot adds.
    var pill by remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
    val colours = androidx.compose.material3.SearchBarDefaults.colors(
        containerColor = fill,
        inputFieldColors = androidx.compose.material3.TextFieldDefaults.colors(
            focusedTextColor = ink, unfocusedTextColor = ink, cursorColor = scheme.primary,
            focusedPlaceholderColor = muted, unfocusedPlaceholderColor = muted,
            focusedLeadingIconColor = muted, unfocusedLeadingIconColor = muted, focusedTrailingIconColor = muted, unfocusedTrailingIconColor = muted,
            focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent, disabledContainerColor = Color.Transparent,
        ),
    )
    androidx.compose.material3.DockedSearchBar(
        inputField = {
            androidx.compose.material3.SearchBarDefaults.InputField(
                query = query, onQueryChange = onQuery, onSearch = { onSearch() }, expanded = false, onExpandedChange = {},
                modifier = Modifier.testTag(tag)
                    .semantics { contentDescription = hint }
                    .then(if (focus != null) Modifier.focusRequester(focus) else Modifier),
                placeholder = { Text(hint) },
                leadingIcon = {
                    GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_search, Modifier.onEndCap({ pill }, atStart = true).testTag("$tag-search"), tint = muted)
                },
                trailingIcon = if (trailing != null) trailing else if (query.isEmpty()) null else ({
                    IconAction(dev.morpheus.app.R.drawable.ic_ms_close, t("Clear"), "$tag-clear", { onQuery("") }, modifier = Modifier.onEndCap({ pill }, atStart = false), tint = muted)
                }),
                colors = colours.inputFieldColors,
            )
        },
        expanded = false, onExpandedChange = {},
        modifier = modifier.fillMaxWidth().onGloballyPositioned { pill = it.boundsInRoot() }.testTag("$tag-pill"),
        shape = CircleShape,
        colors = colours,
        tonalElevation = 0.dp, shadowElevation = 0.dp,
    ) {}
}

@OptIn(ExperimentalMaterial3Api::class)
private val autoCloseDismissers = java.util.WeakHashMap<SheetState, () -> Unit>()

/**
 * A bottom sheet state that remembers if it has been expanded.
 * If the user swipes up to reveal more, swiping back down always closes the sheet
 * instead of returning to the half-open partially expanded state.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun rememberModalBottomSheetState(
    skipPartiallyExpanded: Boolean = false,
    autoCloseWhenExpanded: Boolean = true,
    confirmValueChange: (androidx.compose.material3.SheetValue) -> Boolean = { true },
): SheetState {
    val scope = rememberCoroutineScope()
    val wasExpanded = remember { mutableStateOf(false) }
    var stateRef by remember { mutableStateOf<SheetState?>(null) }
    val state = androidx.compose.material3.rememberModalBottomSheetState(
        skipPartiallyExpanded = skipPartiallyExpanded,
        confirmValueChange = { target ->
            val expanded = wasExpanded.value || stateRef?.currentValue == androidx.compose.material3.SheetValue.Expanded
            if (autoCloseWhenExpanded && expanded && target == androidx.compose.material3.SheetValue.PartiallyExpanded) {
                stateRef?.let { s ->
                    scope.launch {
                        s.hide()
                        if (!s.isVisible) {
                            autoCloseDismissers[s]?.invoke()
                        }
                    }
                }
                false
            } else {
                confirmValueChange(target)
            }
        }
    )
    stateRef = state
    androidx.compose.runtime.LaunchedEffect(state.currentValue) {
        if (state.currentValue == androidx.compose.material3.SheetValue.Expanded) {
            wasExpanded.value = true
        }
    }
    return state
}

/**
 * A bottom sheet: a Material 3 ModalBottomSheet that follows the finger when dragged down starting on the scrim
 * above the sheet (#656), snapping back if let go early or finishing the dismissal with the commit haptic.
 * Supports native predictive back gesture and back button dismissal in one continuous motion from any height.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ModalBottomSheet(
    onDismissRequest: () -> Unit,
    modifier: Modifier = Modifier,
    sheetState: SheetState = rememberModalBottomSheetState(),
    sheetMaxWidth: Dp = BottomSheetDefaults.SheetMaxWidth,
    shape: Shape = BottomSheetDefaults.ExpandedShape,
    containerColor: Color = BottomSheetDefaults.ContainerColor,
    contentColor: Color = contentColorFor(containerColor),
    tonalElevation: Dp = BottomSheetDefaults.Elevation,
    scrimColor: Color = BottomSheetDefaults.ScrimColor,
    dragHandle: @Composable (() -> Unit)? = { SheetHandle() },
    contentWindowInsets: @Composable () -> WindowInsets = { BottomSheetDefaults.windowInsets },
    properties: ModalBottomSheetProperties = ModalBottomSheetDefaults.properties,
    dismissHaptic: Boolean = true,
    content: @Composable ColumnScope.() -> Unit,
) {
    val scope = rememberCoroutineScope()
    val dragOffset = remember { Animatable(0f) }
    val predictiveBackOffset = remember { Animatable(0f) }
    var sheetHeight by remember { mutableFloatStateOf(0f) }
    // The sheet's window: the back preview runs from the sheet's top to the window's bottom edge (#822).
    var containerHeight by remember { mutableFloatStateOf(0f) }
    val travelFrom: (Float) -> Float = { top -> ((if (containerHeight > 0f) containerHeight else sheetHeight) - top).coerceAtLeast(1f) }
    val density = LocalDensity.current
    val context = LocalContext.current
    val touchSlop = remember(density) { ViewConfiguration.get(context).scaledTouchSlop.toFloat() }

    var dismissed by remember { mutableStateOf(false) }
    val latestOnDismiss by rememberUpdatedState(onDismissRequest)
    val dismissOnce: () -> Unit = {
        if (!dismissed) {
            dismissed = true
            latestOnDismiss()
        }
    }
    val latestDismissOnce = rememberUpdatedState(dismissOnce)
    androidx.compose.runtime.LaunchedEffect(sheetState.currentValue) {
        if (sheetState.currentValue != androidx.compose.material3.SheetValue.Hidden) {
            dismissed = false
        }
    }
    DisposableEffect(sheetState) {
        autoCloseDismissers[sheetState] = { latestDismissOnce.value() }
        onDispose { autoCloseDismissers.remove(sheetState) }
    }

    val sheetTop = runCatching { sheetState.requireOffset() }.getOrDefault(0f)
    val backTarget = travelFrom(sheetTop)
    val dragFraction = if (sheetHeight > 0f) (dragOffset.value / sheetHeight).coerceIn(0f, 1f) else 0f
    val backFraction = if (sheetHeight > 0f && backTarget > 0f) (predictiveBackOffset.value / backTarget).coerceIn(0f, 1f) else 0f
    val totalFraction = (dragFraction + backFraction).coerceIn(0f, 1f)
    val effectiveScrimColor = if (totalFraction > 0f) {
        scrimColor.copy(alpha = scrimColor.alpha * (1f - totalFraction))
    } else {
        scrimColor
    }

    androidx.compose.material3.ModalBottomSheet(
        onDismissRequest = dismissOnce,
        modifier = Modifier
            .offset { IntOffset(0, (dragOffset.value + predictiveBackOffset.value).roundToInt()) }
            .onGloballyPositioned { coordinates ->
                sheetHeight = coordinates.size.height.toFloat()
                containerHeight = coordinates.findRootCoordinates().size.height.toFloat()
            }
            .then(modifier),
        sheetState = sheetState,
        sheetMaxWidth = sheetMaxWidth,
        shape = shape,
        containerColor = containerColor,
        contentColor = contentColor,
        tonalElevation = tonalElevation,
        scrimColor = effectiveScrimColor,
        dragHandle = dragHandle,
        contentWindowInsets = contentWindowInsets,
        properties = ModalBottomSheetProperties(
            securePolicy = properties.securePolicy,
            shouldDismissOnBackPress = false,
        ),
    ) {
        // Registered inside the dialog window (before content's BackHandlers, e.g. ActionSheet submenus)
        // and with Material 3's own back callback disabled so native back closes in one motion from any height (#822).
        PredictiveBackHandler(enabled = properties.shouldDismissOnBackPress) { progress: kotlinx.coroutines.flow.Flow<BackEventCompat> ->
            try {
                progress.collect { backEvent ->
                    // The preview tracks the gesture across the whole travel off the window
                    // (#822): a cap part-way down parks the sheet at half-open for the rest of
                    // the swipe, until the finger lifts.
                    val top = runCatching { sheetState.requireOffset() }.getOrDefault(0f)
                    predictiveBackOffset.snapTo(backEvent.progress * travelFrom(top))
                }
                if (dismissHaptic) {
                    (context as? android.app.Activity)?.window?.decorView?.let { Haptics.commit(it) }
                }
                val currentTop = runCatching { sheetState.requireOffset() }.getOrDefault(0f)
                val targetOffset = travelFrom(currentTop)
                val remaining = (targetOffset - predictiveBackOffset.value).coerceAtLeast(0f)
                val spec = if (predictiveBackOffset.value > 0f) {
                    Motion.release<Float>(remaining, 1200f)
                } else {
                    Motion.dismiss<Float>()
                }
                val hide = scope.launch { sheetState.hide() }
                predictiveBackOffset.animateTo(targetOffset, spec)
                hide.join()
                latestDismissOnce.value()
            } catch (_: kotlinx.coroutines.CancellationException) {
                scope.launch {
                    predictiveBackOffset.animateTo(0f, Motion.release(predictiveBackOffset.value, 0f))
                }
            }
        }
        ScrimDragInterceptor(
            dragOffset = dragOffset,
            sheetState = sheetState,
            getSheetHeight = { sheetHeight },
            touchSlop = touchSlop,
            dismissHaptic = dismissHaptic,
            onDismissRequest = dismissOnce,
            scope = scope,
        )
        content()
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ScrimDragInterceptor(
    dragOffset: Animatable<Float, AnimationVector1D>,
    sheetState: SheetState,
    getSheetHeight: () -> Float,
    touchSlop: Float,
    dismissHaptic: Boolean,
    onDismissRequest: () -> Unit,
    scope: CoroutineScope,
) {
    val latestOnDismiss = rememberUpdatedState(onDismissRequest)
    val currentGetInitialSheetTop = rememberUpdatedState({ runCatching { sheetState.requireOffset() }.getOrDefault(Float.MAX_VALUE) })
    val currentGetSheetHeight = rememberUpdatedState(getSheetHeight)
    val currentSheetState = rememberUpdatedState(sheetState)
    var viewRef by remember { mutableStateOf<View?>(null) }
    var isDismissing by remember { mutableStateOf(false) }

    AndroidView(
        factory = { ctx ->
            View(ctx).also { v ->
                viewRef = v
            }
        },
        modifier = Modifier.size(0.dp),
    )

    val currentView = viewRef ?: return
    DisposableEffect(currentView) {
        var window: Window? = null
        var originalCallback: Window.Callback? = null
        var sheetCallback: SheetWindowCallback? = null

        fun install(v: View) {
            val win = v.findDialogWindow() ?: return
            if (window === win && win.callback === sheetCallback) return
            edgeToEdgeDialog(win, v)
            window = win
            val orig = win.callback ?: return
            if (orig is SheetWindowCallback) return
            originalCallback = orig

            val cb = SheetWindowCallback(
                original = orig,
                getInitialSheetTop = { currentGetInitialSheetTop.value() },
                getSheetHeight = { currentGetSheetHeight.value() },
                getDragOffset = { dragOffset.value },
                canExpand = { currentSheetState.value.currentValue == androidx.compose.material3.SheetValue.PartiallyExpanded },
                touchSlop = touchSlop,
                onDrag = { drag ->
                    scope.launch { dragOffset.snapTo(drag) }
                },
                onCommitDismiss = { vy, currentOffset ->
                    isDismissing = true
                    if (dismissHaptic) Haptics.commit(v)
                    scope.launch {
                        val h = currentGetSheetHeight.value().coerceAtLeast(1f)
                        val remaining = (h - currentOffset).coerceAtLeast(0f)
                        dragOffset.animateTo(h, Motion.release(remaining, vy))
                        latestOnDismiss.value()
                    }
                },
                onCommitExpand = { vy, currentOffset ->
                    scope.launch {
                        // Expand the sheet state, and animate the drag offset back to 0.
                        // (The sheet state's own animation will take over once we call expand().)
                        launch { currentSheetState.value.expand() }
                        dragOffset.animateTo(0f, Motion.release(kotlin.math.abs(currentOffset), -vy))
                    }
                },
                onCancelDrag = { vy, currentOffset ->
                    scope.launch {
                        dragOffset.animateTo(0f, Motion.release(kotlin.math.abs(currentOffset), if (currentOffset > 0) -vy else vy))
                    }
                },
                isDismissing = { isDismissing },
            )
            sheetCallback = cb
            win.callback = cb
        }

        fun uninstall() {
            sheetCallback?.cleanUp()
            val win = window
            if (win != null && win.callback === sheetCallback) {
                win.callback = originalCallback
            }
            window = null
            originalCallback = null
            sheetCallback = null
        }

        val attachListener = object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(v: View) { install(v) }
            override fun onViewDetachedFromWindow(v: View) { uninstall() }
        }
        currentView.addOnAttachStateChangeListener(attachListener)
        if (currentView.isAttachedToWindow) {
            install(currentView)
        }

        onDispose {
            currentView.removeOnAttachStateChangeListener(attachListener)
            uninstall()
        }
    }
}

/**
 * A sheet's own window, edge to edge like the activity (#863): transparent system bars with no contrast scrim of the system's, and
 * icons that read over the scrim and the sheet. (The sheet's dialog is a window of its own: the activity's settings do not reach it.)
 */
private fun edgeToEdgeDialog(win: Window, view: View) {
    win.statusBarColor = android.graphics.Color.TRANSPARENT
    win.navigationBarColor = android.graphics.Color.TRANSPARENT
    if (android.os.Build.VERSION.SDK_INT >= 29) {
        win.isStatusBarContrastEnforced = false
        win.isNavigationBarContrastEnforced = false
    }
    androidx.core.view.WindowCompat.getInsetsController(win, view).apply {
        isAppearanceLightStatusBars = Palette.IsLight
        isAppearanceLightNavigationBars = Palette.IsLight
    }
}

internal fun View.findDialogWindow(): Window? {
    var v: View? = this
    while (v != null) {
        if (v is DialogWindowProvider) return v.window
        val parent = v.parent
        v = parent as? View
    }
    var c = context
    while (c is ContextWrapper) {
        if (c is Dialog) return c.window
        c = c.baseContext
    }
    return null
}

@OptIn(ExperimentalMaterial3Api::class)
private class SheetWindowCallback(
    private val original: Window.Callback,
    private val getInitialSheetTop: () -> Float,
    private val getSheetHeight: () -> Float,
    private val getDragOffset: () -> Float,
    private val canExpand: () -> Boolean,
    private val touchSlop: Float,
    private val onDrag: (Float) -> Unit,
    private val onCommitDismiss: (velocity: Float, currentOffset: Float) -> Unit,
    private val onCommitExpand: (velocity: Float, currentOffset: Float) -> Unit,
    private val onCancelDrag: (velocity: Float, currentOffset: Float) -> Unit,
    private val isDismissing: () -> Boolean,
) : Window.Callback by original {
    private var trackingScrim = false
    private var isDraggingScrim = false
    private var downX = 0f
    private var downY = 0f
    private var activePointerId = MotionEvent.INVALID_POINTER_ID
    private var hasSentCancel = false
    private var velocityTracker: VelocityTracker? = null

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (isDismissing()) return true

        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                val sheetTop = getInitialSheetTop()
                val currentOffset = getDragOffset()
                if (sheetTop < Float.MAX_VALUE && event.y < sheetTop + currentOffset) {
                    trackingScrim = true
                    isDraggingScrim = false
                    downX = event.x
                    downY = event.y
                    activePointerId = event.getPointerId(0)
                    hasSentCancel = false
                    velocityTracker?.recycle()
                    velocityTracker = VelocityTracker.obtain().apply { addMovement(event) }
                    return original.dispatchTouchEvent(event)
                } else {
                    trackingScrim = false
                    isDraggingScrim = false
                    return original.dispatchTouchEvent(event)
                }
            }
            MotionEvent.ACTION_MOVE -> {
                if (!trackingScrim) {
                    return original.dispatchTouchEvent(event)
                }
                val pointerIndex = event.findPointerIndex(activePointerId)
                if (pointerIndex < 0) {
                    return original.dispatchTouchEvent(event)
                }
                velocityTracker?.addMovement(event)
                val currentY = event.getY(pointerIndex)
                val currentX = event.getX(pointerIndex)
                val dy = currentY - downY
                val dx = currentX - downX

                if (!isDraggingScrim) {
                    if (kotlin.math.abs(dy) > touchSlop && kotlin.math.abs(dy) > kotlin.math.abs(dx)) {
                        if (dy > 0 || canExpand()) {
                            isDraggingScrim = true
                            if (!hasSentCancel) {
                                hasSentCancel = true
                                val cancel = MotionEvent.obtain(
                                    event.downTime, event.eventTime,
                                    MotionEvent.ACTION_CANCEL,
                                    event.x, event.y, 0
                                )
                                original.dispatchTouchEvent(cancel)
                                cancel.recycle()
                            }
                        }
                    } else if (kotlin.math.abs(dx) > touchSlop && kotlin.math.abs(dx) > kotlin.math.abs(dy)) {
                        trackingScrim = false
                        return original.dispatchTouchEvent(event)
                    } else {
                        return original.dispatchTouchEvent(event)
                    }
                }

                if (isDraggingScrim) {
                    val drag = if (dy > 0) (dy - touchSlop).coerceAtLeast(0f) else (dy + touchSlop).coerceAtMost(0f)
                    onDrag(drag)
                    return true
                }
            }
            MotionEvent.ACTION_UP -> {
                if (!trackingScrim) {
                    return original.dispatchTouchEvent(event)
                }
                trackingScrim = false
                if (isDraggingScrim) {
                    isDraggingScrim = false
                    velocityTracker?.addMovement(event)
                    velocityTracker?.computeCurrentVelocity(1000)
                    val vy = velocityTracker?.getYVelocity(activePointerId) ?: 0f
                    val currentOffset = getDragOffset()
                    val height = getSheetHeight().coerceAtLeast(1f)
                    if (currentOffset > 0f) {
                        val commits = uniffi.morpheus_ffi.swipeCommitsWithVelocity(currentOffset, vy, height) ||
                            currentOffset > height * 0.35f ||
                            (vy > 1000f && currentOffset > touchSlop)
                        if (commits) {
                            onCommitDismiss(vy, currentOffset)
                        } else {
                            onCancelDrag(vy, currentOffset)
                        }
                    } else {
                        val commits = uniffi.morpheus_ffi.swipeCommitsWithVelocity(-currentOffset, -vy, height) ||
                            -currentOffset > height * 0.15f ||
                            (vy < -1000f && -currentOffset > touchSlop)
                        if (commits) {
                            onCommitExpand(vy, currentOffset)
                        } else {
                            onCancelDrag(vy, currentOffset)
                        }
                    }
                    velocityTracker?.recycle()
                    velocityTracker = null
                    return true
                } else {
                    velocityTracker?.recycle()
                    velocityTracker = null
                    return original.dispatchTouchEvent(event)
                }
            }
            MotionEvent.ACTION_CANCEL -> {
                velocityTracker?.recycle()
                velocityTracker = null
                if (trackingScrim) {
                    trackingScrim = false
                    if (isDraggingScrim) {
                        isDraggingScrim = false
                        onCancelDrag(0f, getDragOffset())
                        return true
                    }
                }
                return original.dispatchTouchEvent(event)
            }
        }
        return original.dispatchTouchEvent(event)
    }

    fun cleanUp() {
        velocityTracker?.recycle()
        velocityTracker = null
    }
}

/**
 * Material 3's motion tokens (m3.material.io, Motion > Easing and duration): the easing curves and the durations every transition uses (#464, #465).
 * The emphasized curve is two segments in the spec; the usual single cubic stands in for it, as Material's own libraries do.
 */
object Motion {
    val Standard = androidx.compose.animation.core.CubicBezierEasing(0.2f, 0f, 0f, 1f)
    val StandardDecelerate = androidx.compose.animation.core.CubicBezierEasing(0f, 0f, 0f, 1f)
    val StandardAccelerate = androidx.compose.animation.core.CubicBezierEasing(0.3f, 0f, 1f, 1f)
    val Emphasized = androidx.compose.animation.core.CubicBezierEasing(0.2f, 0f, 0f, 1f)
    val EmphasizedDecelerate = androidx.compose.animation.core.CubicBezierEasing(0.05f, 0.7f, 0.1f, 1f)
    val EmphasizedAccelerate = androidx.compose.animation.core.CubicBezierEasing(0.3f, 0f, 0.8f, 0.15f)

    const val Short1 = 50
    const val Short2 = 100
    const val Short3 = 150
    const val Short4 = 200
    const val Medium1 = 250
    const val Medium2 = 300
    const val Medium3 = 350
    const val Medium4 = 400
    const val Long1 = 450
    const val Long2 = 500

    /** The swipe-down dismiss of a sheet (#683): a short `Dismiss`-ms tween, snappy like pressing Back; nothing lingers. */
    const val Dismiss = 100

    /** The shared axis (X) transition: a pane slides in or out over medium2 on the emphasized curve (the lists, the chat). */
    fun <T> slide() = androidx.compose.animation.core.tween<T>(Medium2, easing = Emphasized)

    /**
     * What a swipe let go of does: a pane swipe and a swipe that springs back finish (or come back) on this one spec (#552). Given how far
     * is left and how fast the finger was going (px/s), the slide goes on at the finger's speed, no slower than the shared 300 ms and no faster than 200 ms (#632).
     * A committed swipe-down dismiss is `Motion.dismiss`, shorter (#683).
     */
    fun <T> release(remaining: Float = 0f, velocity: Float = 0f) =
        if (velocity > 0f && remaining > 0f) androidx.compose.animation.core.tween<T>((remaining / velocity * 1000f).toInt().coerceIn(Short4, Medium2), easing = Emphasized) else slide<T>()

    /**
     * The swipe-down dismiss (#683): a committed swipe down slides the sheet off in a short `Dismiss`-ms tween, completing quickly like
     * pressing Back rather than a lingering 300 ms tween; it does not grow with distance or a fling, and touches are not held back for it.
     */
    fun <T> dismiss() = androidx.compose.animation.core.tween<T>(Dismiss, easing = Standard)
}

/**
 * Moves an icon along the row until its centre is where an icon at the pill's end belongs by the concentric rule: R from the pill's end, R being half the pill's
 * height (an icon of radius r inset R - r). It looks where the icon landed and corrects once, so it holds whatever padding the slot it sits in adds.
 */
@Composable
internal fun Modifier.onEndCap(pill: () -> androidx.compose.ui.geometry.Rect?, atStart: Boolean): Modifier {
    var shift by remember { mutableFloatStateOf(0f) }
    return this
        .offset { IntOffset(shift.roundToInt(), 0) }
        .onGloballyPositioned { at ->
            val bar = pill() ?: return@onGloballyPositioned
            val r = bar.height / 2f
            val want = if (atStart) bar.left + r else bar.right - r
            val off = want - at.boundsInRoot().center.x
            if (kotlin.math.abs(off) > 0.5f) shift += off
        }
}

/**
 * A sender's name does what their picture does: a tap opens their profile, a long press their member menu (the desktop's
 * right click). It stays a modifier on the inline text (a Surface or a button would break the row's baseline); shared here
 * so every screen's inline tappable text is one building block (#857).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.senderTaps(message: uniffi.morpheus_ffi.MessageItem): Modifier {
    val openProfile = LocalOpenProfile.current ?: return this
    val memberMenu = LocalOpenMemberMenu.current
    val room = LocalProfileRoom.current
    return this.combinedClickable(
        onClick = { openProfile(message.senderId, message.senderName, message.senderAvatar, room) },
        onLongClick = if (memberMenu != null && room != null) ({ memberMenu(message.senderId, message.senderName, room) }) else null,
    )
}

// The shared surfaces every screen paints with: a Material 3 Surface that lays its content out as a Box, Row or Column.
// A screen that needs a coloured area uses one of these instead of a Box/Row/Column painting its own background (#857).

/** A Surface whose content is a Column filling it (or wrapping it, for a strip or a bar: `fill = false`). */
@Composable
fun SurfaceColumn(
    modifier: Modifier = Modifier,
    contentModifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.surface,
    verticalArrangement: Arrangement.Vertical = Arrangement.Top,
    horizontalAlignment: Alignment.Horizontal = Alignment.Start,
    fill: Boolean = true,
    content: @Composable ColumnScope.() -> Unit,
) = Surface(modifier, color = color) { Column(contentModifier.then(if (fill) Modifier.fillMaxSize() else Modifier.fillMaxWidth()), verticalArrangement = verticalArrangement, horizontalAlignment = horizontalAlignment, content = content) }

/** A Surface whose content is a Row filling it (or wrapping it, for a bar: `fill = false`). */
@Composable
fun SurfaceRow(
    modifier: Modifier = Modifier,
    contentModifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.surface,
    horizontalArrangement: Arrangement.Horizontal = Arrangement.Start,
    verticalAlignment: Alignment.Vertical = Alignment.Top,
    fill: Boolean = true,
    content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit,
) = Surface(modifier, color = color) { androidx.compose.foundation.layout.Row(contentModifier.then(if (fill) Modifier.fillMaxSize() else Modifier.fillMaxWidth()), horizontalArrangement, verticalAlignment, content = content) }

/** A Surface whose content is a Box filling it (or wrapping it: `fill = false`). */
@Composable
fun SurfaceBox(
    modifier: Modifier = Modifier,
    contentModifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.surface,
    contentAlignment: Alignment = Alignment.TopStart,
    shape: Shape = androidx.compose.ui.graphics.RectangleShape,
    border: androidx.compose.foundation.BorderStroke? = null,
    fill: Boolean = true,
    content: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit,
) = Surface(modifier, shape = shape, color = color, border = border) { Box(contentModifier.then(if (fill) Modifier.fillMaxSize() else Modifier), contentAlignment = contentAlignment, content = content) }

/**
 * A long press on an M3 Surface that also takes a tap: material3 1.3's Surface has `onClick` only, so the long press is a
 * gesture on the same shared surface (#857). The tap still goes to the Surface's own onClick; this consumes only a held press.
 */
fun Modifier.longPress(action: () -> Unit): Modifier = this.pointerInput(action) {
    awaitEachGesture {
        // Seen in the Initial pass, before the Surface's own clickable consumes the down: a held press is ours, a tap stays theirs.
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        val slop = viewConfiguration.touchSlop
        var ended = false
        withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
            while (true) {
                val change = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == down.id }
                if (change == null || !change.pressed || (change.position - down.position).getDistance() > slop) {
                    ended = true
                    break
                }
            }
        }
        if (ended) return@awaitEachGesture
        action()
        // Consume the rest of the gesture so the release does not also count as a tap.
        while (true) {
            val change = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == down.id } ?: break
            change.consume()
            if (!change.pressed) break
        }
    }
}

/** The drag handle's own area at the top of every bottom sheet: the pill sits [SheetHandleTop] from the sheet's top edge (#948). */
val SheetHandleArea = 32.dp

/** From the sheet's top edge to the handle's pill. The M3 default is 22 dp; every sheet of the app has it this much closer to the top. */
val SheetHandleTop = 12.dp

/**
 * The one drag handle of every bottom sheet (#948): the M3 pill (32 x 4 dp, the sheet's on-surface at 40 %) [SheetHandleTop] from the
 * sheet's top edge in an area [SheetHandleArea] tall (the 12 dp above it and 16 dp below it, so a finger still has it), the same on the
 * action sheet, the pickers, the account switcher and the call's control sheet. `tag` names the area for the tests; the pill is
 * `sheet-handle-pill`.
 */
@Composable
fun SheetHandle(modifier: Modifier = Modifier, tag: String = "sheet-drag-handle") {
    Box(modifier.fillMaxWidth().height(SheetHandleArea).testTag(tag), contentAlignment = Alignment.TopCenter) {
        Surface(
            Modifier.padding(top = SheetHandleTop).size(width = 32.dp, height = 4.dp).testTag("sheet-handle-pill"),
            shape = CircleShape,
            color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.4f),
        ) {}
    }
}

/**
 * Fades in once, when it is first composed (#1029): alpha 0 to 1 over the short-4 motion token on the decelerate curve. The layout is the
 * final one from the first frame, so nothing moves; for things that appear at one place (a banner, the typing line), never for lazy rows
 * (they are composed again every time they scroll into view).
 */
@Composable
fun Modifier.fadeInOnce(): Modifier {
    val alpha = remember { Animatable(0f) }
    androidx.compose.runtime.LaunchedEffect(Unit) { alpha.animateTo(1f, androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.StandardDecelerate)) }
    return this.graphicsLayer { this.alpha = alpha.value }
}

/**
 * How far something that arrives after its place was drawn has come in (#1029): 0 to 1 over the short-4 token, or 1 at once when it was
 * already there (`immediate`: kept in memory, or on screen since the first frame). Read it in a graphics layer, so only the draw changes.
 */
@Composable
fun rememberArrival(immediate: Boolean): Animatable<Float, androidx.compose.animation.core.AnimationVector1D> {
    val at = remember { Animatable(if (immediate) 1f else 0f) }
    androidx.compose.runtime.LaunchedEffect(Unit) { if (at.value < 1f) at.animateTo(1f, androidx.compose.animation.core.tween(Motion.Short4, easing = Motion.StandardDecelerate)) }
    return at
}

/** Fades in once over short-4 when first composed unless `immediate` (alpha only: the layout is final from the first frame). */
@Composable
fun Modifier.fadeInUnless(immediate: Boolean): Modifier {
    val arrived = rememberArrival(immediate)
    return this.graphicsLayer { alpha = arrived.value }
}

/**
 * How many pushed pages are being swiped or are sliding away right now (#1029): while any is, the lists under the pushed screen are brought back
 * (faded in) before the page is gone, so it never reveals a screen that is not yet drawn, and a covered screen leaves the tree after a fade, not in one frame.
 */
object CoverGate {
    val moving = androidx.compose.runtime.mutableIntStateOf(0)
}
