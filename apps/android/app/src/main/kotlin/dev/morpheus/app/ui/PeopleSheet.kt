package dev.morpheus.app.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ScrollableTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.collectAsState
import dev.morpheus.app.People

/** A tab of the people sheet: its label (an emoji and its count) and the people under it (user IDs). */
class PeopleGroup(val key: String, val label: String, val people: List<String>)

/**
 * The people list both "Seen by" (#601) and a reaction's long press (#602) open: a bottom sheet with a title, an optional tab per group (an
 * emoji and its count), and one Material 3 list item per person (picture and name; a tap opens their profile). It opens at its first item.
 * Its structure is the core's `screenId` (#963); rows are tagged "<row prefix>-<user id>", tabs "<id>-tab-<group>".
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PeopleSheet(screenId: String, groups: List<PeopleGroup>, room: String?, first: Int = 0, onClose: () -> Unit) {
    // The sheet's structure is the core's (#963): its title, tab and list ids, the row prefix. `screenId` is `reactions-sheet` or `read-by-sheet`.
    val def = rememberScreen(screenId)
    val tag = def.id
    val title = def.part("people-title").items.first().label
    val tabTag = def.part("people-tabs").items.first().id
    val listTag = def.part("people-list").items.first().id
    val rowTag = def.part("people-list").items.last().id
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val names by People.names.collectAsState()
    val avatars by People.avatars.collectAsState()
    var selected by remember { mutableIntStateOf(first.coerceIn(0, (groups.size - 1).coerceAtLeast(0))) }
    val people = groups.getOrNull(selected)?.people.orEmpty()
    people.forEach { People.want(it, room) }
    val openProfile = LocalOpenProfile.current
    ModalBottomSheet(onDismissRequest = onClose, sheetState = state, containerColor = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Column(Modifier.fillMaxWidth().testTag(tag)) {
            Text(title, Modifier.padding(horizontal = Space.lg, vertical = Space.sm).testTag(def.part("people-title").items.first().id), style = MaterialTheme.typography.titleMedium)
            if (groups.size > 1) {
                ScrollableTabRow(selectedTabIndex = selected, containerColor = MaterialTheme.colorScheme.surfaceContainerHigh, edgePadding = Space.sm) {
                    groups.forEachIndexed { i, g ->
                        Tab(selected = i == selected, onClick = { selected = i }, modifier = Modifier.testTag("$tabTag-${g.key}")) {
                            Text(g.label, Modifier.padding(horizontal = Space.sm, vertical = Space.sm))
                        }
                    }
                }
            }
            val list = rememberLazyListState()
            // The list starts at its first person, whichever tab it was left on (#568).
            LaunchedEffect(selected) { list.scrollToItem(0) }
            LazyColumn(Modifier.stretch(list).fillMaxWidth().testTag(listTag), state = list) {
                items(people, key = { it }) { id ->
                    val name = People.nameOf(id, names)
                    ListRow(
                        name, "$rowTag-$id",
                        modifier = Modifier.animateItem(),
                        leading = { Avatar(avatars[id], name, Size.avatar, key = null) },
                    ) { openProfile?.invoke(id, name, avatars[id], room) }
                }
            }
        }
    }
}
