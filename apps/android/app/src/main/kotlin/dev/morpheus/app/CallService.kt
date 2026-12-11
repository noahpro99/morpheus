package dev.morpheus.app

import dev.morpheus.app.ui.t
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.BitmapFactory
import android.os.Build
import android.os.IBinder
import androidx.compose.ui.graphics.toArgb

/**
 * A call is the phone's call while it lasts: a foreground service (which also
 * keeps the microphone working with the app in the background) with an
 * ongoing call notification, in Android's call style where there is one,
 * naming the room, with Hang up. [CallModel] starts and stops it.
 */
class CallService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        // With no call going, the route it set goes back to the system.
        try {
            if (CallModel.current == null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val audioManager = getSystemService(AUDIO_SERVICE) as? android.media.AudioManager
                audioManager?.clearCommunicationDevice()
                CallModel.communicationSet = null
            }
            stopForeground(STOP_FOREGROUND_REMOVE)
            getSystemService(NotificationManager::class.java)?.cancel(ID)
        } catch (e: Exception) {
            android.util.Log.w("MorpheusCalls", "error in CallService onDestroy: $e")
        } finally {
            super.onDestroy()
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        try {
            when (intent?.action) {
                STOP -> {
                    stopForeground(STOP_FOREGROUND_REMOVE)
                    stopSelf()
                }
                HANG_UP -> {
                    CallModel.current?.hangUp()
                    stopForeground(STOP_FOREGROUND_REMOVE)
                    stopSelf()
                }
                MUTE -> CallModel.current?.toggleMute()
                DEAFEN -> CallModel.current?.toggleDeafen()
                else -> {
                    val room = intent?.getStringExtra("room").orEmpty().ifEmpty { t("Call") }
                    val notification = build(room, intent?.getBooleanExtra("muted", false) == true, intent?.getBooleanExtra("deafened", false) == true, intent?.getByteArrayExtra("picture"))
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        startForeground(ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
                    } else {
                        startForeground(ID, notification)
                    }
                }
            }
        } catch (e: Exception) {
            android.util.Log.w("MorpheusCalls", "error in CallService onStartCommand: $e")
        }
        return START_NOT_STICKY
    }

    private fun build(room: String, muted: Boolean, deafened: Boolean, picture: ByteArray?): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, t("Ongoing calls"), NotificationManager.IMPORTANCE_LOW).apply { setSound(null, null) },
        )
        val hangUp = PendingIntent.getService(
            this, 1, Intent(this, CallService::class.java).setAction(HANG_UP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val open = PendingIntent.getActivity(
            this, 2, Intent(this, MainActivity::class.java).apply { flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = Notification.Builder(this, CHANNEL)
            .setSmallIcon(applicationInfo.icon)
            .setContentTitle(room)
            .setContentText("In a call")
            .setOngoing(true)
            .setCategory(Notification.CATEGORY_CALL)
            .setContentIntent(open)
        // The room's picture (its server's for a channel, the room's own otherwise), and its letter avatar when there
        // is none (#867): the call is recognised from the shade and the lock screen, never the app's own icon.
        val icon = picture?.let { BitmapFactory.decodeByteArray(it, 0, it.size) } ?: letterIcon(room)
        builder.setLargeIcon(icon)
        // Collapsed and quiet: no big content, a low-importance channel (no heads-up). Mute, Deafen (their words follow the call) and Hang up work from the
        // shade and the lock screen; the call's own state flows back and the notification is posted again (#494).
        fun action(code: Int, name: String, what: String) = Notification.Action.Builder(null, name, PendingIntent.getService(this, code, Intent(this, CallService::class.java).setAction(what), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)).build()
        builder.addAction(action(3, if (muted) t("Unmute") else t("Mute"), MUTE))
        builder.addAction(action(4, if (deafened) t("Undeafen") else t("Deafen"), DEAFEN))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setStyle(Notification.CallStyle.forOngoingCall(Person.Builder().setName(room).setIcon(android.graphics.drawable.Icon.createWithBitmap(icon)).build(), hangUp))
        } else {
            builder.addAction(Notification.Action.Builder(null, t("Disconnect"), hangUp).build())
        }
        return builder.build()
    }

    /** The room's letter avatar as a bitmap: its first letter on the colour the avatar takes in this theme (#847, #867). */
    private fun letterIcon(name: String): android.graphics.Bitmap {
        val px = 192
        val bitmap = android.graphics.Bitmap.createBitmap(px, px, android.graphics.Bitmap.Config.ARGB_8888)
        val canvas = android.graphics.Canvas(bitmap)
        val (fill, ink) = dev.morpheus.app.ui.avatarColours(name, dev.morpheus.app.ui.Palette.scheme)
        canvas.drawCircle(px / 2f, px / 2f, px / 2f, android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply { color = fill.toArgb() })
        val glyph = name.trimStart('#', '@', ' ').take(1).uppercase()
        if (glyph.isNotEmpty()) {
            val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
                color = ink.toArgb()
                textSize = px * 0.42f
                typeface = android.graphics.Typeface.create(android.graphics.Typeface.DEFAULT, android.graphics.Typeface.BOLD)
            }
            val bounds = android.graphics.Rect().also { paint.getTextBounds(glyph, 0, glyph.length, it) }
            canvas.drawText(glyph, px / 2f - bounds.exactCenterX(), px / 2f - bounds.exactCenterY(), paint)
        }
        return bitmap
    }

    companion object {
        const val CHANNEL = "ongoing_calls_quiet"
        const val ID = 4242
        const val STOP = "dev.morpheus.app.STOP_CALL"
        const val HANG_UP = "dev.morpheus.app.HANG_UP"
        const val MUTE = "dev.morpheus.app.MUTE_CALL"
        const val DEAFEN = "dev.morpheus.app.DEAFEN_CALL"

        /** The call in `roomId` is going (empty: it ended); `picture` is what the room's icon is (null: its letter). */
        fun update(context: Context, roomId: String, room: String, muted: Boolean = false, deafened: Boolean = false, picture: ByteArray? = null) {
            val intent = Intent(context, CallService::class.java)
            try {
                if (roomId.isEmpty()) {
                    context.getSystemService(NotificationManager::class.java)?.cancel(ID)
                    context.startService(intent.setAction(STOP))
                } else {
                    context.startForegroundService(intent.putExtra("room_id", roomId).putExtra("room", room).putExtra("muted", muted).putExtra("deafened", deafened).putExtra("picture", picture))
                }
            } catch (e: Exception) {
                android.util.Log.w("MorpheusCalls", "the call service did not start: $e")
            }
        }
    }
}
