package dev.morpheus.app.ui

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Surface
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** An unread count: the accent fill with text that reads on it (a muted room's is flat). */
@Composable
fun UnreadBadge(count: ULong, tag: String, muted: Boolean = false, modifier: Modifier = Modifier) {
    val fill = if (muted) MaterialTheme.colorScheme.surfaceContainerHigh else MaterialTheme.colorScheme.primary
    Pill(if (count > 99UL) "99+" else count.toString(), fill, if (muted) MaterialTheme.colorScheme.onSurfaceVariant else onColour(fill), tag, modifier)
}

/** A mention count: the danger fill, so it reads before an unread one. */
@Composable
fun BadgePill(count: ULong, highlight: Boolean, tag: String, modifier: Modifier = Modifier) {
    val fill = if (highlight) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.surfaceContainerHigh
    val content = if (highlight) MaterialTheme.colorScheme.onError else MaterialTheme.colorScheme.onSurface
    Pill(count.toString(), fill, content, tag, modifier, if (highlight) "mentions" else "unread")
}

@Composable
fun MentionPill(count: ULong, tag: String, modifier: Modifier = Modifier) {
    BadgePill(count, true, tag, modifier)
}

@Composable
private fun Pill(text: String, fill: Color, content: Color, tag: String, modifier: Modifier, kind: String? = null) {
    SurfaceBox(
        modifier.defaultMinSize(minWidth = 20.dp, minHeight = 20.dp).clip(CircleShape),
        color = fill,
        contentAlignment = Alignment.Center,
        fill = false,
    ) {
        Text(text, Modifier.padding(horizontal = 8.dp).testTag(tag).then(if (kind != null) Modifier.semantics { stateDescription = kind } else Modifier), color = content, style = MaterialTheme.typography.labelMedium)
    }
}


/**
 * A bare icon button (an icon in a 48 dp touch target) that says what it does: `tag` is the button's. `enabled` greys it where the
 * action is not available (a channel's arrow at the end of its list, #927).
 */
@Composable
fun IconAction(@androidx.annotation.DrawableRes icon: Int, description: String, tag: String, onClick: () -> Unit, modifier: Modifier = Modifier, tint: Color = Color.Unspecified, enabled: Boolean = true) {
    IconButton(
        onClick,
        modifier.size(Size.target).semantics { contentDescription = description }.testTag(tag),
        enabled = enabled,
    ) { GlyphIcon(icon, tint = tint) }
}

/** The bar on top of a screen: a Material 3 TopAppBar (a title and actions; no back button: the system back goes back) in the colour of the rail, a hairline below. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TopBar(
    title: String,
    modifier: Modifier = Modifier,
    titleTag: String? = null,
    onTitle: (() -> Unit)? = null,
    titleStyle: androidx.compose.ui.text.TextStyle? = null,
    container: Color = Color.Unspecified,
    navigationIcon: @Composable () -> Unit = {},
    actions: @Composable RowScope.() -> Unit = {},
) {
    val fill = if (container == Color.Unspecified) MaterialTheme.colorScheme.background else container
    // #863: the bar's own colour runs up under the status bar (the app is edge to edge), and its content stays below it.
    Surface(modifier.fillMaxWidth(), color = fill) {
    Column(Modifier.statusBarsPadding()) {
        // The bar is 56 dp tall here (a Material bar is 64): centred in a box that cuts the difference off, so every screen keeps its height.
        Box(Modifier.fillMaxWidth().height(Size.topBar).clipToBounds()) {
        TopAppBar(
            modifier = Modifier.wrapContentHeight(unbounded = true),
            title = {
                val headline: @Composable () -> Unit = {
                    Text(
                        title,
                        Modifier.then(if (titleTag != null) Modifier.testTag(titleTag) else Modifier),
                        style = titleStyle ?: MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                if (onTitle != null) Surface(onClick = onTitle, color = Color.Transparent) { headline() } else headline()
            },
            navigationIcon = navigationIcon,
            actions = actions,
            windowInsets = WindowInsets(0),
            colors = TopAppBarDefaults.topAppBarColors(
                containerColor = fill,
                scrolledContainerColor = fill,
                titleContentColor = MaterialTheme.colorScheme.onBackground,
                actionIconContentColor = MaterialTheme.colorScheme.onBackground,
            ),
        )
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
    }
    }
}

/** A Material 3 heading over a group inside a page: label-large in the primary colour (read against the page, #266). */
@Composable
fun SmallHeading(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier, style = MaterialTheme.typography.labelLarge, color = readable(MaterialTheme.colorScheme.primary, MaterialTheme.colorScheme.surface))
}

/** A Material 3 section heading over a group of rows: label-large, in the primary colour. */
@Composable
fun SectionHeader(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.fillMaxWidth().padding(start = Space.lg, end = Space.lg, top = Space.lg, bottom = Space.xs),
        style = MaterialTheme.typography.labelLarge,
        color = readable(MaterialTheme.colorScheme.primary, MaterialTheme.colorScheme.surface),
    )
}

/**
 * Nothing here yet, in Material 3 (#895): a 96 dp tonal container (secondaryContainer) with a 48 dp icon in onSecondaryContainer,
 * a titleLarge headline and a bodyMedium supporting line centred under it (at most 280 dp wide), and the screen's obvious next
 * step as a tonal button when there is one. It rests in the lower part of the screen, near the thumb, like every page (#471).
 */
@Composable
fun EmptyState(
    @androidx.annotation.DrawableRes icon: Int,
    title: String,
    body: String,
    modifier: Modifier = Modifier,
    tag: String = "empty-state",
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    SurfaceColumn(
        modifier.fillMaxSize().padding(horizontal = Space.xl, vertical = Space.xl).testTag(tag),
        color = MaterialTheme.colorScheme.surface,
        verticalArrangement = Arrangement.Bottom,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        SurfaceBox(
            Modifier.size(96.dp).testTag("empty-state-icon"),
            color = MaterialTheme.colorScheme.secondaryContainer,
            contentAlignment = Alignment.Center,
            shape = CircleShape,
        ) {
            GlyphIcon(icon, size = 48.dp, tint = MaterialTheme.colorScheme.onSecondaryContainer)
        }
        Text(
            title,
            Modifier.padding(top = Space.xl).widthIn(max = 280.dp),
            style = MaterialTheme.typography.titleLarge,
            color = MaterialTheme.colorScheme.onSurface,
            textAlign = androidx.compose.ui.text.style.TextAlign.Center,
        )
        Text(
            body,
            Modifier.padding(top = Space.sm).widthIn(max = 280.dp),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = androidx.compose.ui.text.style.TextAlign.Center,
        )
        if (actionLabel != null && onAction != null) {
            SettingsButton(actionLabel, "empty-state-action", onAction, Modifier.padding(top = Space.lg), kind = SettingsButtonKind.Tonal, gutter = false)
        }
    }
}

/** A grey bar that breathes while the real thing loads. */
@Composable
fun SkeletonBar(width: androidx.compose.ui.unit.Dp, height: androidx.compose.ui.unit.Dp = 12.dp, round: Boolean = false) {
    val pulse by rememberInfiniteTransition(label = "skeleton").animateFloat(
        initialValue = 0.35f, targetValue = 0.75f,
        animationSpec = infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "skeleton-alpha",
    )
    Surface(
        Modifier.size(width, height).clip(if (round) CircleShape else RoundedCornerShape(Radius.sm)),
        color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = pulse),
    ) {}
}

/** One skeleton row (the real one's shape and size): RowHeight tall (a Material 3 one-line list item, #570), its icon centred on the RowIconLine, one line of title (#694, #807). */
@Composable
fun SkeletonItem(i: Int, avatars: Boolean, modifier: Modifier = Modifier) {
    Row(Modifier.height(RowHeight).fillMaxWidth().then(modifier), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.padding(start = RowIconLine - Space.lg - (if (avatars) Size.avatar else RowGlyph) / 2), verticalAlignment = Alignment.CenterVertically) {
            if (avatars) SkeletonBar(Size.avatar, Size.avatar, round = true) else SkeletonBar(RowGlyph, RowGlyph, round = false)
        }
        androidx.compose.foundation.layout.Spacer(Modifier.width(Space.md))
        SkeletonBar((100 + (i * 31) % 90).dp, 16.dp)
    }
}

/** A few rows' worth of skeleton, for a list that has not come yet: each row is the real row's shape and size, so the grey bars stand in for exactly what is loading (#694). */
@Composable
fun SkeletonRows(count: Int = 6, avatars: Boolean = true, modifier: Modifier = Modifier) {
    androidx.compose.runtime.SideEffect { dev.morpheus.app.AppState.loadingSeen = true }
    // A static column, not a lazy one: the skeletons are the list's own shape, laid out, not paged (#694).
    Column(modifier.fillMaxWidth().testTag("skeleton")) {
        repeat(count) { i -> SkeletonItem(i, avatars) }
    }
}

/** One of the desktop's icons (Lucide, generated into res/drawable by scripts/android-icons.sh), tinted. */
@Composable
fun GlyphIcon(@androidx.annotation.DrawableRes id: Int, modifier: Modifier = Modifier, size: androidx.compose.ui.unit.Dp = 24.dp, tint: Color = Color.Unspecified) {
    val name = androidx.compose.ui.platform.LocalContext.current.resources.getResourceEntryName(id)
    Icon(androidx.compose.ui.res.painterResource(id), null, modifier.size(size).semantics { iconName = name }, tint = if (tint == Color.Unspecified) LocalContentColor.current else tint)
}

/** The drawable an icon shows (its resource name, `ic_ms_headphones`): the debug bridge reads it, so a test says which glyph a control has. */
val IconName = androidx.compose.ui.semantics.SemanticsPropertyKey<String>("IconName")
var androidx.compose.ui.semantics.SemanticsPropertyReceiver.iconName by IconName

/** Where a sent message is (`remote`, `sent`: taken by the server, waiting for its echo, or `sending`): the debug bridge reads it (#397). */
val SendState = androidx.compose.ui.semantics.SemanticsPropertyKey<String>("SendState")
var androidx.compose.ui.semantics.SemanticsPropertyReceiver.sendState by SendState

/** The corner radius, in dp, of a rounded icon or a settings row's outer corners in its group (the bridge reads it for the concentric and settings-group checks). */
val CornerDp = androidx.compose.ui.semantics.SemanticsPropertyKey<Float>("CornerDp")
var androidx.compose.ui.semantics.SemanticsPropertyReceiver.cornerDp by CornerDp
