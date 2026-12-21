package com.dkaapis.sigma.presentation.player.settings

import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.widget.SwitchCompat
import androidx.coordinatorlayout.widget.CoordinatorLayout
import com.dkaapis.sigma.R
import com.dkaapis.sigma.data.local.PlayerSettingsStorage
import com.dkaapis.sigma.domain.model.AppUpdate
import com.dkaapis.sigma.presentation.common.createExpandedSheet
import com.dkaapis.sigma.presentation.player.settings.model.PlayerSettingsPayload
import com.google.android.material.bottomsheet.BottomSheetBehavior
import com.google.android.material.bottomsheet.BottomSheetDialog

/**
 * Controller BottomSheetDialog pengaturan player signage.
 * Menangani tampilan status perangkat, switch telemetri, dan aksi unbind perangkat.
 */
class PlayerSettingsDialog(
    private val context: Context
) {
    private var activeDialog: BottomSheetDialog? = null
    private var availableAppUpdate: AppUpdate? = null
    private var onAppUpdateRequested: (AppUpdate) -> Unit = {}

    fun isShowing(): Boolean = activeDialog?.isShowing == true

    fun dismiss() {
        activeDialog?.dismiss()
        activeDialog = null
    }

    fun show(payload: PlayerSettingsPayload) {
        if (isShowing()) return

        availableAppUpdate = payload.availableAppUpdate
        onAppUpdateRequested = payload.onAppUpdateRequested
        val dialog = createExpandedSheet(
            context, R.layout.bottom_sheet_player_settings,
            landscapeMaxDp = 580, portraitMaxDp = 480, heightFraction = 0.92f to 0.85f
        ).apply { setOnDismissListener { activeDialog = null } }
        activeDialog = dialog

        dialog.findViewById<TextView>(R.id.tvSettingsDeviceId)?.text =
            "ID Layar: ${payload.deviceId.ifBlank { "(Belum terdaftar)" }}"

        dialog.findViewById<TextView>(R.id.tvSettingsServerUrl)?.text =
            "Server: ${payload.serverHost}:${payload.serverGrpcPort}"

        bindAppUpdate(dialog)

        dialog.findViewById<SwitchCompat>(R.id.switchProgressUpload)?.apply {
            isChecked = payload.isProgressUploadEnabled
            setOnCheckedChangeListener { _, isChecked ->
                payload.onProgressUploadToggled(isChecked)
            }
        }

        bindKioskControls(dialog, payload.isKioskModeEnabled)
        bindRotationControls(dialog, payload.displayRotationMode, payload.onDisplayRotationChanged)

        dialog.findViewById<SwitchCompat>(R.id.switchKioskMode)?.apply {
            isChecked = payload.isKioskModeEnabled
            setOnCheckedChangeListener { _, isChecked ->
                payload.onKioskModeToggled(isChecked)
                bindKioskControls(dialog, isChecked)
            }
        }

        dialog.findViewById<Button>(R.id.btnSleepScreenNow)?.setOnClickListener {
            dialog.dismiss()
            payload.onScreenSleepRequested()
        }

        dialog.findViewById<Button>(R.id.btnExitApp)?.setOnClickListener {
            dialog.dismiss()
            payload.onExitAppRequested()
        }

        dialog.findViewById<Button>(R.id.btnDismissSettings)?.setOnClickListener {
            dialog.dismiss()
        }

        dialog.findViewById<Button>(R.id.btnUnbindDevice)?.setOnClickListener {
            showUnbindConfirmation {
                dialog.dismiss()
                payload.onUnbindRequested()
            }
        }

        dialog.show()
    }

    private fun bindRotationControls(
        dialog: BottomSheetDialog,
        initialMode: String,
        onChanged: (String) -> Unit
    ) {
        val tvSummary = dialog.findViewById<TextView>(R.id.tvDisplayRotationSummary)
        val btnSelect = dialog.findViewById<Button>(R.id.btnSelectDisplayRotation) ?: return
        var currentMode = initialMode

        val modes = listOf(
            PlayerSettingsStorage.ROTATION_AUTO to "Auto Portrait (Otomatis untuk Smart TV)",
            PlayerSettingsStorage.ROTATION_0 to "Normal (0° Landscape)",
            PlayerSettingsStorage.ROTATION_90 to "Portrait Kanan (90°)",
            PlayerSettingsStorage.ROTATION_180 to "Terbalik (180°)",
            PlayerSettingsStorage.ROTATION_270 to "Portrait Kiri (270°)"
        )

        fun updateSummary(mode: String) {
            val label = modes.firstOrNull { it.first == mode }?.second ?: modes.first().second
            tvSummary?.text = "Mode saat ini: $label"
        }

        updateSummary(currentMode)

        btnSelect.setOnClickListener {
            val labels = modes.map { it.second }.toTypedArray()
            val selectedIndex = modes.indexOfFirst { it.first == currentMode }.coerceAtLeast(0)
            AlertDialog.Builder(context)
                .setTitle("Pilih Rotasi Layar")
                .setSingleChoiceItems(labels, selectedIndex) { alert, which ->
                    val chosen = modes[which].first
                    currentMode = chosen
                    updateSummary(chosen)
                    onChanged(chosen)
                    alert.dismiss()
                }
                .setNegativeButton("Batal", null)
                .show()
        }
    }

    private fun bindKioskControls(dialog: BottomSheetDialog, enabled: Boolean) {
        val container = dialog.findViewById<View>(R.id.layoutKioskActions) ?: return
        if (!enabled) {
            container.visibility = View.GONE
            return
        }
        container.visibility = View.VISIBLE

        val isDefaultHome = isDefaultHomeLauncher()
        val hasOverlay = Build.VERSION.SDK_INT < Build.VERSION_CODES.M || Settings.canDrawOverlays(context)

        dialog.findViewById<TextView>(R.id.tvKioskLauncherStatus)?.text = buildString {
            append(if (isDefaultHome) "Launcher Default: Aktif" else "Launcher Default: Belum dipilih")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                append(if (hasOverlay) "  •  Overlay Autostart: Diizinkan" else "  •  Overlay Autostart: Belum diizinkan")
            }
        }

        val homeIntent = resolveHomeLauncherIntent()
        dialog.findViewById<Button>(R.id.btnSetDefaultLauncher)?.apply {
            visibility = if (!isDefaultHome && homeIntent != null) View.VISIBLE else View.GONE
            setOnClickListener {
                homeIntent?.let {
                    launchSettingsSafely(it, "Buka: Apps → Default apps → Home app → HNDSigma")
                }
            }
        }

        val overlayIntent = resolveOverlaySettingsIntent()
        dialog.findViewById<Button>(R.id.btnGrantOverlayPermission)?.apply {
            visibility = if (!hasOverlay && overlayIntent != null) View.VISIBLE else View.GONE
            setOnClickListener {
                overlayIntent?.let {
                    launchSettingsSafely(it, "Buka: Apps → Special app access → Display over other apps → HNDSigma")
                }
            }
        }

        val accessibilityIntent = resolveAccessibilitySettingsIntent()
        dialog.findViewById<Button>(R.id.btnOpenAccessibilitySettings)?.apply {
            visibility = if (accessibilityIntent != null) View.VISIBLE else View.GONE
            setOnClickListener {
                accessibilityIntent?.let {
                    launchSettingsSafely(it, "Buka: System / Device Preferences → Accessibility → HNDSigma")
                }
            }
        }
    }

    private fun isDefaultHomeLauncher(): Boolean {
        val homeIntent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME)
        val resolveInfo = runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.resolveActivity(
                    homeIntent,
                    PackageManager.ResolveInfoFlags.of(PackageManager.MATCH_DEFAULT_ONLY.toLong())
                )
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.resolveActivity(homeIntent, PackageManager.MATCH_DEFAULT_ONLY)
            }
        }.getOrNull()
        return resolveInfo?.activityInfo?.packageName == context.packageName
    }

    private fun resolveHomeLauncherIntent(): Intent? {
        val homeSettings = Intent(Settings.ACTION_HOME_SETTINGS).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        if (isIntentSupported(homeSettings)) return homeSettings

        return resolveMainSettingsFallback()
    }

    private fun resolveOverlaySettingsIntent(): Intent? {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            val overlayIntent = Intent(
                Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                Uri.fromParts("package", context.packageName, null)
            ).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (isIntentSupported(overlayIntent)) return overlayIntent
        }

        val appDetails = Intent(
            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            Uri.fromParts("package", context.packageName, null)
        ).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return if (isIntentSupported(appDetails)) appDetails else resolveMainSettingsFallback()
    }

    private fun resolveAccessibilitySettingsIntent(): Intent? {
        val serviceFlatName = "${context.packageName}/${com.dkaapis.sigma.service.KioskAccessibilityService::class.java.name}"
        val accessibilityIntent = Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            putExtra(":settings:fragment_args_key", serviceFlatName)
        }
        if (isIntentSupported(accessibilityIntent)) return accessibilityIntent

        val tvAccessibility = Intent().apply {
            setClassName("com.android.tv.settings", "com.android.tv.settings.system.AccessibilityActivity")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            putExtra(":settings:fragment_args_key", serviceFlatName)
        }
        if (isIntentSupported(tvAccessibility)) return tvAccessibility

        return resolveMainSettingsFallback()
    }

    private fun resolveMainSettingsFallback(): Intent? {
        val mainSettings = Intent(Settings.ACTION_SETTINGS).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return if (isIntentSupported(mainSettings)) mainSettings else null
    }

    private fun isIntentSupported(intent: Intent): Boolean =
        runCatching {
            val info = intent.resolveActivityInfo(context.packageManager, 0) ?: return false
            val pkg = info.packageName.orEmpty().lowercase()
            !pkg.contains("frameworkpackagestubs") && !pkg.contains(".stub")
        }.getOrDefault(false)

    private fun launchSettingsSafely(intent: Intent, fallbackHint: String? = null) {
        val opened = runCatching {
            context.startActivity(intent)
            if (intent.action == Settings.ACTION_SETTINGS && !fallbackHint.isNullOrBlank()) {
                Toast.makeText(context, fallbackHint, Toast.LENGTH_LONG).show()
            }
        }.isSuccess
        if (!opened && !fallbackHint.isNullOrBlank()) {
            Toast.makeText(context, fallbackHint, Toast.LENGTH_LONG).show()
        }
    }

    fun updateAvailableAppUpdate(update: AppUpdate?) {
        availableAppUpdate = update
        activeDialog?.let(::bindAppUpdate)
    }

    private fun bindAppUpdate(dialog: BottomSheetDialog) {
        val card = dialog.findViewById<View>(R.id.cardAppUpdate) ?: return
        val update = availableAppUpdate
        if (update == null || update.isForceUpdate) {
            card.visibility = View.GONE
            return
        }

        card.visibility = View.VISIBLE
        dialog.findViewById<TextView>(R.id.tvSettingsAppUpdateVersion)?.text =
            context.getString(
                R.string.settings_app_update_version,
                update.versionName,
                update.versionCode
            )
        dialog.findViewById<TextView>(R.id.tvSettingsAppUpdateNotes)?.text =
            update.releaseNotes.ifBlank { context.getString(R.string.settings_app_update_default_notes) }
        dialog.findViewById<Button>(R.id.btnSettingsAppUpdate)?.setOnClickListener {
            val selectedUpdate = availableAppUpdate ?: return@setOnClickListener
            dialog.dismiss()
            onAppUpdateRequested(selectedUpdate)
        }
    }

    private fun showUnbindConfirmation(onConfirmed: () -> Unit) {
        AlertDialog.Builder(context)
            .setTitle("Putus Hubungan Layar?")
            .setMessage("Layar ini akan diputuskan dari CMS Studio dan kembali ke mode pairing awal. Seluruh kredensial pairing lokal akan dihapus.")
            .setPositiveButton("Putus Hubungan") { _, _ -> onConfirmed() }
            .setNegativeButton("Batal", null)
            .show()
    }
}
