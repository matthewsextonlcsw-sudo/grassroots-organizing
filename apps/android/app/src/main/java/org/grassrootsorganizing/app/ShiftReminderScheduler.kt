package org.grassrootsorganizing.app

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat

/**
 * Zero-PII local shift reminder scheduler for Android (24h & 2h before shift start).
 * Works 100% offline with zero central push token or phone/email collection.
 */
object ShiftReminderScheduler {
    private const val CHANNEL_ID = "grassroots_shift_reminders"

    fun ensureChannel(context: Context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val mgr = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            val ch = NotificationChannel(
                CHANNEL_ID,
                "Shift Reminders",
                NotificationManager.IMPORTANCE_DEFAULT
            )
            mgr.createNotificationChannel(ch)
        }
    }

    fun scheduleShiftReminders(
        context: Context,
        shiftId: String,
        eventTitle: String,
        shiftLabel: String,
        shiftStartEpochMillis: Long
    ): Int {
        ensureChannel(context)
        val alarmMgr = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        val offsets = listOf(
            "24h" to 24L * 3600L * 1000L,
            "2h" to 2L * 3600L * 1000L
        )
        var scheduled = 0
        val now = System.currentTimeMillis()
        for ((suffix, offsetMs) in offsets) {
            val fireAt = shiftStartEpochMillis - offsetMs
            if (fireAt <= now) continue
            val intent = Intent(context, ShiftReminderReceiver::class.java).apply {
                putExtra("title", "$eventTitle — $shiftLabel")
                putExtra("body", if (suffix == "24h") "Starts tomorrow." else "Starts in 2 hours.")
                putExtra("notif_id", (shiftId + suffix).hashCode())
            }
            val pi = PendingIntent.getBroadcast(
                context,
                (shiftId + suffix).hashCode(),
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            alarmMgr.set(AlarmManager.RTC_WAKEUP, fireAt, pi)
            scheduled++
        }
        return scheduled
    }
}

class ShiftReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        ShiftReminderScheduler.ensureChannel(context)
        val title = intent.getStringExtra("title") ?: "Volunteer Shift"
        val body = intent.getStringExtra("body") ?: "Reminder"
        val notifId = intent.getIntExtra("notif_id", 1001)
        val mgr = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val notif = NotificationCompat.Builder(context, "grassroots_shift_reminders")
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle(title)
            .setContentText(body)
            .setAutoCancel(true)
            .build()
        mgr.notify(notifId, notif)
    }
}
