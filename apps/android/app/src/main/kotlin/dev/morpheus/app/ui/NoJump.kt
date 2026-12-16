package dev.morpheus.app.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import uniffi.morpheus_ffi.ReactionItem

/**
 * Nothing on screen ever jumps (AGENTS.md section 4, #904): what would make a row on screen taller after it was drawn is held back while
 * the row stays composed. The lazy list drops a row's state when it scrolls out of view, so it comes in the next time the row is drawn:
 * off screen, not under the reader's eyes. `free` is the newest row of a list that follows the bottom, which may grow and push the
 * timeline up. (The same decisions the desktop takes in `view_model::no_jump`.)
 */
private class Held<T>(var value: T)

/** `value`, except that a change `changesHeight` says would resize the row waits until the row is composed again. */
@Composable
fun <T> heldWhileVisible(value: T, free: Boolean, changesHeight: (T, T) -> Boolean): T {
    val held = remember { Held(value) }
    if (free || !changesHeight(held.value, value)) held.value = value
    return held.value
}

/**
 * The reaction pills a row draws. The reader's own reaction — the pills this screen just tapped (`tapped`) — is their own input,
 * so it shows at once and the row may grow for it (AGENTS.md section 4, #938). Everything else waits while the row is being read,
 * as it always did (#904), including this account's reactions from another device. `free` is the newest row of a list that follows
 * the bottom, where everything may grow.
 */
@Composable
fun reactionsWhileVisible(reactions: List<ReactionItem>, free: Boolean, tapped: Set<String>): List<ReactionItem> =
    heldWhileVisible(reactions, free) { drawn, now ->
        val before = others(drawn, tapped)
        val after = others(now, tapped)
        before.isEmpty() != after.isEmpty() || before.size != after.size
    }

/** The keys of everyone's pills but this screen's own taps: what another person's reaction changes in a row. */
private fun others(reactions: List<ReactionItem>, tapped: Set<String>): List<String> =
    reactions.filter { !(it.mine && it.key in tapped) }.map { it.key }

/** Whether late content (a link card) may be drawn: only if ready when the row was first drawn, or once the row is the newest of a following list. */
@Composable
fun allowedLate(key: Any, readyAtFirstDraw: () -> Boolean, free: Boolean): Boolean {
    val held = remember(key) { Held(readyAtFirstDraw()) }
    if (free) held.value = true
    return held.value
}
