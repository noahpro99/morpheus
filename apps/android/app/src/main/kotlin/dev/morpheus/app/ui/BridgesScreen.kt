package dev.morpheus.app.ui

import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.morpheus.app.AppModel
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch
import uniffi.morpheus_ffi.BridgeBot
import uniffi.morpheus_ffi.BridgeListener
import uniffi.morpheus_ffi.BridgePhase
import uniffi.morpheus_ffi.BridgeSnapshot

/** The localpart of a bot's ID, for test tags (`@discordbot:server` -> `discordbot`). */
private fun local(bot: String) = bot.trimStart('@').substringBefore(':')

/**
 * Settings > Bridges (#107): connect Discord, WhatsApp, Telegram, Signal and the other
 * networks through the mautrix bridge bots of the server. The conversation with each bot runs
 * in Rust (`BridgeHandle`, the same login steps as the desktop's page); this draws what it
 * pushes: the status, the QR code (the bot's image), the question to answer.
 */
@Composable
fun BridgesScreen(app: AppModel) {
    BackHandler { app.closeBridges() }
    val language by app.language.collectAsState()
    var bots by remember { mutableStateOf<List<BridgeBot>?>(null) }
    var note by remember { mutableStateOf<String?>(null) }
    var botOpen by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    fun find() {
        scope.launch {
            try { bots = app.morpheus.bridgeBots() } catch (e: Exception) { note = e.sentence(); bots = bots ?: emptyList() }
        }
    }
    LaunchedEffect(Unit) { find() }

    LaunchedEffect(note) { note?.let { Toasts.say(it, "bridges-note", long = true) } }
    // No title bar (#878): the page opens on its own section header.
    ScreenScaffold("bridges-screen", {}) { inner ->
        val pageScroll = rememberScrollState()
        Column(
            Modifier.stretch(pageScroll).fillMaxSize().padding(inner).verticalScroll(pageScroll).padding(vertical = Space.lg),
            verticalArrangement = Arrangement.spacedBy(Space.sm),
        ) {
            SettingsTitle(t("Bridges"))
            SettingsNote(t("Connect chats from other networks. Morpheus messages the bridge's bot for you and shows what to scan or type."))
            val shown = bots
            if (shown == null) {
                SettingsNote(t("Looking for bridges..."), tag = "bridges-looking")
            } else if (shown.isEmpty()) {
                SettingsNote(t("No bridge bots were found on your server. If your bridge's bot has another name, add it below."), tag = "bridges-none")
            }
            for (bot in shown.orEmpty()) BridgeCard(app, bot, language)

            SettingsTitle(t("Another bridge bot"), Modifier.padding(top = Space.lg))
            SettingsNote(t("Bridges are run by your server's administrator. If the bot of yours has another name, type it here."))
            var typed by remember { mutableStateOf("") }
            fun add() {
                val name = typed
                if (name.isBlank()) return
                scope.launch {
                    try {
                        app.morpheus.addBridgeBot(name)
                        typed = ""
                        note = null
                        find()
                    } catch (e: Exception) {
                        note = e.sentence()
                    }
                }
            }
            // #881: the bot's name is typed in a dialog the row opens, not in a box on the page.
            ListRow(t("Another bridge bot"), "bridge-bot-row", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_add) }, onClick = { botOpen = true })
            if (botOpen) {
                ConfirmDialog(
                    title = t("Another bridge bot"),
                    confirm = t("Add"), confirmTag = "bridge-bot-add",
                    confirmEnabled = typed.isNotBlank(),
                    onConfirm = { botOpen = false; add() },
                    onDismiss = { botOpen = false },
                    content = {
                        SettingsTextField(typed, { typed = it }, t("Another bridge bot"), "bridge-bot-input", Modifier.padding(top = Space.md), gutter = false, placeholder = t("Bot name, e.g. discordbot or @bot:example.org"))
                    },
                )
            }
        }
    }
}

@Composable
private fun BridgeCard(app: AppModel, bot: BridgeBot, language: String) {
    val id = local(bot.bot)
    var snapshot by remember(bot.bot) { mutableStateOf(BridgeSnapshot(BridgePhase.UNKNOWN, "Not connected", null, null)) }
    val handle = remember(bot.bot) {
        app.morpheus.openBridge(bot.bot, object : BridgeListener {
            override fun onBridge(snapshot2: BridgeSnapshot) {
                snapshot = snapshot2
            }
        })
    }
    DisposableEffect(handle) { onDispose { handle.stop() } }
    val phase = snapshot.phase
    val connecting = phase == BridgePhase.STARTING || phase == BridgePhase.QR || phase == BridgePhase.PROMPT
    val status = t(snapshot.label) + if (phase == BridgePhase.LOGGED_IN && snapshot.detail != null) " " + t("as %{who}", "who" to snapshot.detail!!) else ""

    Column(Modifier.fillMaxWidth().testTag("bridge-row-$id"), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
        SettingsGroup(null, "bridge-$id") {
            SettingsInfoRow(
                bot.name, "bridge-info-$id", headlineTag = "bridge-name-$id", supporting = status, supportingTag = "bridge-status-$id",
                leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_link) },
            )
            SettingsInfoRow(bot.bot, "bridge-bot-$id", small = true)
        }
        if (connecting) SettingsNote(t(bot.steps), tag = "bridge-steps-$id")
        val picture = remember(snapshot.qr) {
            snapshot.qr?.let { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() }
        }
        if (phase == BridgePhase.QR && picture != null) {
            Image(picture, null, Modifier.padding(horizontal = Space.lg).size(220.dp).testTag("bridge-qr-$id"))
        }
        if (phase == BridgePhase.PROMPT) {
            SettingsNote(snapshot.detail.orEmpty(), tag = "bridge-question-$id")
            var answer by remember(snapshot.detail) { mutableStateOf("") }
            var answerOpen by remember(bot.bot) { mutableStateOf(false) }
            // #881: the answer is typed in a dialog the row opens, not in a box on the page.
            ListRow(t("Type your answer"), "bridge-answer-row-$id", leading = { GlyphIcon(dev.morpheus.app.R.drawable.ic_ms_send) }, onClick = { answerOpen = true })
            if (answerOpen) {
                ConfirmDialog(
                    title = t("Type your answer"),
                    confirm = t("Send"), confirmTag = "bridge-send-$id",
                    confirmEnabled = answer.isNotBlank(),
                    onConfirm = { handle.answer(answer); answer = ""; answerOpen = false },
                    onDismiss = { answerOpen = false; answer = "" },
                    content = {
                        SettingsTextField(answer, { answer = it }, t("Type your answer"), "bridge-answer-$id", Modifier.padding(top = Space.md), gutter = false)
                    },
                )
            }
        }
        if ((phase == BridgePhase.ERROR || phase == BridgePhase.NEEDS_LOGIN) && snapshot.detail != null) {
            SettingsNote(snapshot.detail.orEmpty(), tag = "bridge-error-$id", error = true)
        }
        Row(Modifier.padding(horizontal = Space.lg), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
            if (phase == BridgePhase.LOGGED_IN) {
                SettingsButton(t("Log out"), "bridge-logout-$id", { handle.logOut() }, kind = SettingsButtonKind.Tonal, gutter = false)
            } else if (connecting) {
                SettingsButton(t("Cancel"), "bridge-cancel-$id", { handle.cancel() }, kind = SettingsButtonKind.Tonal, gutter = false)
            } else {
                SettingsButton(t(if (phase == BridgePhase.NEEDS_LOGIN) "Log in again" else "Connect"), "bridge-connect-$id", { handle.connect() }, kind = SettingsButtonKind.Filled, gutter = false)
            }
            if (!connecting) SettingsButton(t("Check status"), "bridge-check-$id", { handle.check() }, kind = SettingsButtonKind.Text, gutter = false)
        }
    }
}
