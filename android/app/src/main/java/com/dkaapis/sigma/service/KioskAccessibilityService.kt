package com.dkaapis.sigma.service

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Path
import android.os.Build
import android.util.Log
import android.view.Display
import android.view.accessibility.AccessibilityEvent
import com.dkaapis.sigma.data.local.PlayerSettingsStorage
import com.dkaapis.sigma.presentation.player.PlayerActivity
import java.io.ByteArrayOutputStream
import java.lang.ref.WeakReference
import java.util.concurrent.Executors

/**
 * Layanan Aksesibilitas Kiosk untuk Google TV / Android TV (Opsional).
 * Hanya berjalan apabila mode Kiosk diaktifkan oleh pengguna di Pengaturan Layar.
 */
class KioskAccessibilityService : AccessibilityService() {

    private val screenshotExecutor = Executors.newSingleThreadExecutor()

    override fun onServiceConnected() {
        super.onServiceConnected()
        weakInstance = WeakReference(this)
        if (!PlayerSettingsStorage(this).isKioskModeEnabled()) {
            Log.i(TAG, "Mode Kiosk nonaktif di pengaturan; KioskAccessibilityService tetap siap untuk remote VNC bila diizinkan.")
            return
        }
        Log.i(TAG, "KioskAccessibilityService aktif. Menjaga HNDSigma aktif di Google TV.")
        launchPlayerIfNeeded()
    }

    override fun onDestroy() {
        if (weakInstance?.get() === this) weakInstance = null
        runCatching { screenshotExecutor.shutdownNow() }
        super.onDestroy()
    }

    fun performTap(normX: Float, normY: Float): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) return false
        val dm = resources.displayMetrics
        val px = (normX.coerceIn(0f, 1f) * dm.widthPixels).coerceIn(1f, (dm.widthPixels - 1).toFloat())
        val py = (normY.coerceIn(0f, 1f) * dm.heightPixels).coerceIn(1f, (dm.heightPixels - 1).toFloat())
        val path = Path().apply { moveTo(px, py) }
        val gesture = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(path, 0L, 60L))
            .build()
        return dispatchGesture(gesture, null, null)
    }

    fun performSwipe(x1: Float, y1: Float, x2: Float, y2: Float, durationMs: Long = 250L): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) return false
        val dm = resources.displayMetrics
        val sx = (x1.coerceIn(0f, 1f) * dm.widthPixels).coerceIn(1f, (dm.widthPixels - 1).toFloat())
        val sy = (y1.coerceIn(0f, 1f) * dm.heightPixels).coerceIn(1f, (dm.heightPixels - 1).toFloat())
        val ex = (x2.coerceIn(0f, 1f) * dm.widthPixels).coerceIn(1f, (dm.widthPixels - 1).toFloat())
        val ey = (y2.coerceIn(0f, 1f) * dm.heightPixels).coerceIn(1f, (dm.heightPixels - 1).toFloat())
        val path = Path().apply {
            moveTo(sx, sy)
            lineTo(ex, ey)
        }
        val gesture = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(path, 0L, durationMs.coerceIn(50L, 1500L)))
            .build()
        return dispatchGesture(gesture, null, null)
    }

    fun performGlobalNav(key: String): Boolean {
        return when (key.uppercase()) {
            "BACK" -> performGlobalAction(GLOBAL_ACTION_BACK)
            "HOME" -> performGlobalAction(GLOBAL_ACTION_HOME)
            "RECENTS" -> performGlobalAction(GLOBAL_ACTION_RECENTS)
            else -> false
        }
    }

    fun captureScreenJpeg(maxWidth: Int, quality: Int, onResult: (ByteArray?, Int, Int) -> Unit) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            onResult(null, 0, 0)
            return
        }
        try {
            takeScreenshot(
                Display.DEFAULT_DISPLAY,
                screenshotExecutor,
                object : TakeScreenshotCallback {
                    override fun onSuccess(screenshot: ScreenshotResult) {
                        var hwBitmap: Bitmap? = null
                        var swBitmap: Bitmap? = null
                        var scaled: Bitmap? = null
                        try {
                            hwBitmap = Bitmap.wrapHardwareBuffer(screenshot.hardwareBuffer, screenshot.colorSpace)
                            if (hwBitmap == null) {
                                onResult(null, 0, 0)
                                return
                            }
                            swBitmap = hwBitmap.copy(Bitmap.Config.ARGB_8888, false)
                            val w = swBitmap.width
                            val h = swBitmap.height
                            val targetW = w.coerceAtMost(maxWidth.coerceAtLeast(320))
                            val targetH = ((h.toFloat() / w.coerceAtLeast(1)) * targetW).toInt().coerceAtLeast(180)
                            scaled = if (w > targetW) Bitmap.createScaledBitmap(swBitmap, targetW, targetH, true) else swBitmap
                            val out = ByteArrayOutputStream()
                            scaled.compress(Bitmap.CompressFormat.JPEG, quality.coerceIn(30, 85), out)
                            onResult(out.toByteArray(), scaled.width, scaled.height)
                        } catch (e: Throwable) {
                            Log.w(TAG, "takeScreenshot encode gagal: ${e.message}")
                            onResult(null, 0, 0)
                        } finally {
                            runCatching { screenshot.hardwareBuffer.close() }
                            if (scaled != null && scaled !== swBitmap) scaled.recycle()
                            swBitmap?.recycle()
                            hwBitmap?.recycle()
                        }
                    }

                    override fun onFailure(errorCode: Int) {
                        Log.d(TAG, "takeScreenshot gagal (errorCode=$errorCode)")
                        onResult(null, 0, 0)
                    }
                }
            )
        } catch (e: Throwable) {
            Log.w(TAG, "takeScreenshot exception: ${e.message}")
            onResult(null, 0, 0)
        }
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null || event.eventType != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) return
        if (System.currentTimeMillis() < suppressAutoReturnUntilMs) return
        if (!PlayerSettingsStorage(this).isKioskModeEnabled()) return
        val pkgName = event.packageName?.toString() ?: return

        // Periksa apakah layar beralih ke launcher Google TV / Android TV
        if (isStockLauncherPackage(pkgName)) {
            Log.d(TAG, "Terdeteksi launcher sistem ($pkgName). Mengalihkan kembali ke HNDSigma Player...")
            launchPlayerIfNeeded()
        }
    }

    override fun onInterrupt() {
        Log.w(TAG, "KioskAccessibilityService diinterupsi.")
    }

    fun launchPlayerIfNeeded() {
        try {
            val intent = Intent(this, PlayerActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT)
            }
            startActivity(intent)
        } catch (e: Throwable) {
            Log.e(TAG, "Gagal meluncurkan PlayerActivity dari KioskAccessibilityService: ${e.message}")
        }
    }

    companion object {
        private const val TAG = "HNDKioskService"
        @Volatile
        var weakInstance: WeakReference<KioskAccessibilityService>? = null

        @Volatile
        private var suppressAutoReturnUntilMs: Long = 0L

        fun suppressAutoReturnFor(durationMs: Long = 30_000L) {
            suppressAutoReturnUntilMs = System.currentTimeMillis() + durationMs
        }

        fun clearAutoReturnSuppression() {
            suppressAutoReturnUntilMs = 0L
        }

        private val STOCK_LAUNCHER_PACKAGES = setOf(
            "com.google.android.apps.tv.launcherx",    // Google TV launcher
            "com.google.android.tvlauncher",           // Android TV home launcher
            "com.google.android.tungsten.setupwraith", // Setup wizard
            "com.google.android.katniss",              // Google Assistant TV launcher overlay
            "com.google.android.deskclock",            // Screen saver / Clock Daydream
            "com.google.android.backdrop"              // Google TV Ambient Mode / Screensaver
        )

        fun isStockLauncherPackage(pkg: String): Boolean {
            return pkg in STOCK_LAUNCHER_PACKAGES ||
                    pkg.contains("launcherx", ignoreCase = true) ||
                    pkg.contains("screensaver", ignoreCase = true) ||
                    pkg.contains("dreams", ignoreCase = true) ||
                    pkg.contains("backdrop", ignoreCase = true) ||
                    (pkg.contains("tvlauncher", ignoreCase = true) && !pkg.contains("sigma", ignoreCase = true))
        }
    }
}
