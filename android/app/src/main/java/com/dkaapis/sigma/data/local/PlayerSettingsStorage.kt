package com.dkaapis.sigma.data.local

import android.content.ComponentName
import android.content.Context
import android.content.SharedPreferences
import android.content.pm.PackageManager
import androidx.core.content.edit
import com.dkaapis.sigma.service.BootReceiver
import com.dkaapis.sigma.service.KioskAccessibilityService

/**
 * Penyimpanan preferensi operasional player (toggle upload progres unduhan & mode Kiosk/Autostart opsional).
 */
class PlayerSettingsStorage(private val context: Context) {

    private val prefs: SharedPreferences =
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun isProgressUploadEnabled(): Boolean =
        prefs.getBoolean(KEY_PROGRESS_UPLOAD_ENABLED, true)

    fun setProgressUploadEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_PROGRESS_UPLOAD_ENABLED, enabled).apply()
    }

    fun getDismissedAppUpdateId(): String? =
        prefs.getString(KEY_DISMISSED_APP_UPDATE_ID, null)

    fun setDismissedAppUpdateId(updateId: String) {
        prefs.edit { putString(KEY_DISMISSED_APP_UPDATE_ID, updateId) }
    }

    fun getDisplayRotationMode(): String =
        prefs.getString(KEY_DISPLAY_ROTATION_MODE, ROTATION_AUTO) ?: ROTATION_AUTO

    fun setDisplayRotationMode(mode: String) {
        prefs.edit().putString(KEY_DISPLAY_ROTATION_MODE, mode).apply()
    }

    fun isKioskModeEnabled(): Boolean =
        prefs.getBoolean(KEY_KIOSK_MODE_ENABLED, false)

    fun setKioskModeEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_KIOSK_MODE_ENABLED, enabled).apply()
        applyKioskComponentsState(enabled)
    }

    /**
     * Mengaktifkan atau menonaktifkan komponen KioskAccessibilityService & BootReceiver secara dinamis.
     * Default di AndroidManifest adalah disabled (false) agar lolos scanning Google Play Protect.
     */
    fun applyKioskComponentsState(enabled: Boolean = isKioskModeEnabled()) {
        runCatching {
            val pm = context.packageManager
            val state = if (enabled) {
                PackageManager.COMPONENT_ENABLED_STATE_ENABLED
            } else {
                PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            }
            pm.setComponentEnabledSetting(
                ComponentName(context, KioskAccessibilityService::class.java),
                PackageManager.COMPONENT_ENABLED_STATE_ENABLED,
                PackageManager.DONT_KILL_APP
            )
            pm.setComponentEnabledSetting(
                ComponentName(context, BootReceiver::class.java),
                state,
                PackageManager.DONT_KILL_APP
            )
            pm.setComponentEnabledSetting(
                ComponentName(context.packageName, "com.dkaapis.sigma.presentation.player.KioskHomeLauncherAlias"),
                state,
                PackageManager.DONT_KILL_APP
            )
        }
    }

    companion object {
        private const val PREFS_NAME = "dka_player_settings"
        private const val KEY_PROGRESS_UPLOAD_ENABLED = "progress_upload_enabled"
        private const val KEY_DISMISSED_APP_UPDATE_ID = "dismissed_app_update_id"
        private const val KEY_KIOSK_MODE_ENABLED = "kiosk_mode_enabled"
        private const val KEY_DISPLAY_ROTATION_MODE = "display_rotation_mode"

        const val ROTATION_AUTO = "AUTO"
        const val ROTATION_0 = "ROTATE_0"
        const val ROTATION_90 = "ROTATE_90"
        const val ROTATION_180 = "ROTATE_180"
        const val ROTATION_270 = "ROTATE_270"
    }
}
