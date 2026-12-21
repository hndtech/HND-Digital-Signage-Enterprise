package com.dkaapis.sigma.service

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.UserManager
import android.provider.Settings
import android.util.Log
import androidx.core.content.ContextCompat
import com.dkaapis.sigma.data.local.PlayerSettingsStorage
import com.dkaapis.sigma.presentation.player.PlayerActivity

class BootReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        val action = intent.action ?: return
        if (action !in ALLOWED_ACTIONS) return

        // Hindari crash Credential-Encrypted SharedPreferences jika perangkat belum unlocked
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            val userManager = context.getSystemService(UserManager::class.java)
            if (userManager != null && !userManager.isUserUnlocked) {
                Log.d(TAG, "Perangkat belum unlocked; autostart ditunda.")
                return
            }
        }

        val isKioskEnabled = runCatching {
            PlayerSettingsStorage(context).isKioskModeEnabled()
        }.getOrDefault(false)

        if (!isKioskEnabled) {
            Log.d(TAG, "Autostart ($action) dilewati karena Mode Kiosk nonaktif.")
            return
        }
        val canDrawOverlays = Build.VERSION.SDK_INT < Build.VERSION_CODES.M ||
            runCatching { Settings.canDrawOverlays(context) }.getOrDefault(false)
        Log.i(TAG, "Menerima broadcast autostart ($action). Overlay=$canDrawOverlays. Menyiapkan peluncuran HNDSigma Player...")

        if (action == Intent.ACTION_BOOT_COMPLETED || action == Intent.ACTION_USER_UNLOCKED) {
            runCatching {
                ContextCompat.startForegroundService(
                    context.applicationContext,
                    Intent(context.applicationContext, PlayerForegroundService::class.java)
                )
            }.onFailure {
                Log.w(TAG, "Gagal memulai PlayerForegroundService saat boot: ${it.message}")
            }
        }

        val launchIntent = context.packageManager.getLaunchIntentForPackage(context.packageName)?.apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        } ?: Intent(context, PlayerActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }

        // 1. Peluncuran langsung (berhasil jika default launcher, punya SYSTEM_ALERT_WINDOW, atau exemption boot)
        try {
            context.startActivity(launchIntent)
            Log.i(TAG, "startActivity PlayerActivity berhasil dipanggil.")
        } catch (e: Throwable) {
            Log.w(TAG, "startActivity langsung dibatasi sistem Android (${e.message}). Menggunakan fallback AlarmManager...")
        }

        // 2. Fallback AlarmManager inexact (aman tanpa izin SCHEDULE_EXACT_ALARM di Android 12–14+)
        try {
            val pendingIntent = PendingIntent.getActivity(
                context.applicationContext,
                7777,
                launchIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            val alarmManager = context.getSystemService(Context.ALARM_SERVICE) as? AlarmManager
            alarmManager?.set(
                AlarmManager.RTC_WAKEUP,
                System.currentTimeMillis() + 800,
                pendingIntent
            )
        } catch (e: Throwable) {
            Log.w(TAG, "Gagal menjadwalkan alarm startup fallback: ${e.message}")
        }
    }

    companion object {
        private const val TAG = "HNDBootReceiver"
        private val ALLOWED_ACTIONS = setOf(
            Intent.ACTION_BOOT_COMPLETED,
            "android.intent.action.QUICKBOOT_POWERON",
            Intent.ACTION_USER_UNLOCKED,
            Intent.ACTION_MY_PACKAGE_REPLACED
        )
    }
}
