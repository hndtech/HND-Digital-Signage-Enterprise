package com.dkaapis.sigma.receiver

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log
import androidx.core.content.ContextCompat
import com.dkaapis.sigma.presentation.player.PlayerActivity
import com.dkaapis.sigma.service.PlayerForegroundService

/**
 * Selalu aktif (android:enabled="true") agar setelah update OTA APK selesai,
 * koneksi DisplayStream (PlayerForegroundService) dan PlayerActivity langsung terbuka kembali
 * meskipun Mode Kiosk tidak diaktifkan.
 */
class PackageReplacedReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        Log.i(TAG, "ACTION_MY_PACKAGE_REPLACED diterima. Menghidupkan kembali PlayerForegroundService & PlayerActivity...")

        runCatching {
            ContextCompat.startForegroundService(
                context.applicationContext,
                Intent(context.applicationContext, PlayerForegroundService::class.java)
            )
        }.onFailure { err ->
            Log.w(TAG, "Gagal memulai PlayerForegroundService pasca-update: ${err.message}")
        }

        val launchIntent = Intent(context, PlayerActivity::class.java).apply {
            addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or
                    Intent.FLAG_ACTIVITY_CLEAR_TOP or
                    Intent.FLAG_ACTIVITY_SINGLE_TOP
            )
        }

        // Lapis 1: Peluncuran langsung (berhasil jika Device Owner atau SYSTEM_ALERT_WINDOW)
        runCatching {
            context.startActivity(launchIntent)
        }.onFailure { err ->
            Log.w(TAG, "Direct startActivity pasca-update diblokir (${err.message}); menjadwalkan Alarm fallback.")
        }

        // Lapis 2: AlarmManager fallback (+1.5s) jika proses lama masih teardown saat broadcast tiba
        runCatching {
            val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
            val pendingIntent = PendingIntent.getActivity(context, 4099, launchIntent, piFlags)
            val alarmManager = context.getSystemService(Context.ALARM_SERVICE) as? AlarmManager
            val triggerAt = System.currentTimeMillis() + 1500L
            if (alarmManager != null) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                    alarmManager.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pendingIntent)
                } else {
                    alarmManager.setExact(AlarmManager.RTC_WAKEUP, triggerAt, pendingIntent)
                }
            }
        }.onFailure { err ->
            Log.w(TAG, "Gagal menjadwalkan Alarm fallback pasca-update: ${err.message}")
        }
    }

    companion object {
        private const val TAG = "PackageReplacedReceiver"
    }
}
