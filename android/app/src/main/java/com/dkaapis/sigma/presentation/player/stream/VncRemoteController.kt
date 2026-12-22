package com.dkaapis.sigma.presentation.player.stream

import android.app.Activity
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.PixelCopy
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import com.dkaapis.sigma.service.KioskAccessibilityService
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Pengendali Embedded VNC (Capture layar JPEG + injeksi Tap/Swipe/D-Pad)
 * lewat kanal DisplayStream tanpa membutuhkan port TCP 5900.
 */
class VncRemoteController(
    private val scope: CoroutineScope,
    private val activityProvider: () -> Activity?,
    private val onFrameReady: (jpegBytes: ByteArray, width: Int, height: Int) -> Unit
) {
    private var captureJob: Job? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private val captureInFlight = AtomicBoolean(false)
    @Volatile private var captureStartedAtMs: Long = 0L
    @Volatile private var lastActivityAtMs: Long = 0L
    @Volatile private var consecutiveBlackFrames: Int = 0
    @Volatile private var hasDeliveredNonBlackFrame: Boolean = false

    fun handleControl(payloadJson: String) {
        val json = runCatching { JSONObject(payloadJson) }.getOrNull() ?: return
        val action = json.optString("action").lowercase()
        lastActivityAtMs = System.currentTimeMillis()

        when (action) {
            "start" -> {
                val fps = json.optInt("fps", 15).coerceIn(1, 30)
                val maxWidth = json.optInt("maxWidth", 800).coerceIn(320, 1280)
                val quality = json.optInt("quality", 65).coerceIn(30, 90)
                startCapture(fps, maxWidth, quality)
            }
            "stop" -> stopCapture()
            "tap" -> {
                val x = json.optDouble("x", 0.5).toFloat()
                val y = json.optDouble("y", 0.5).toFloat()
                executeTap(x, y)
            }
            "swipe" -> {
                val x1 = json.optDouble("x1", 0.5).toFloat()
                val y1 = json.optDouble("y1", 0.5).toFloat()
                val x2 = json.optDouble("x2", 0.5).toFloat()
                val y2 = json.optDouble("y2", 0.5).toFloat()
                val dur = json.optLong("durationMs", 250L)
                executeSwipe(x1, y1, x2, y2, dur)
            }
            "key" -> {
                val key = json.optString("key")
                executeKey(key)
            }
        }
    }

    private fun startCapture(fps: Int, maxWidth: Int, quality: Int) {
        captureJob?.cancel()
        captureInFlight.set(false)
        consecutiveBlackFrames = 0
        hasDeliveredNonBlackFrame = false
        setVncSessionActive(true)
        lastActivityAtMs = System.currentTimeMillis()
        val useAccessibility = KioskAccessibilityService.weakInstance?.get() != null &&
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.R
        val baseIntervalMs = (1000L / fps).coerceAtLeast(33L)
        // Android 11–13 membatasi takeScreenshot ~1–2 FPS; Android 7 memakai GPU TextureView.getBitmap
        val intervalMs = when {
            useAccessibility && Build.VERSION.SDK_INT <= Build.VERSION_CODES.TIRAMISU -> maxOf(baseIntervalMs, 550L)
            Build.VERSION.SDK_INT < Build.VERSION_CODES.O -> maxOf(baseIntervalMs, 250L)
            else -> baseIntervalMs
        }

        captureJob = scope.launch(Dispatchers.Default) {
            Log.i(TAG, "Memulai sesi capture VNC (${fps} FPS, interval=${intervalMs}ms, maxWidth=${maxWidth}px, quality=${quality}%)")
            while (isActive) {
                val now = System.currentTimeMillis()
                if (now - lastActivityAtMs > IDLE_TIMEOUT_MS) {
                    Log.i(TAG, "Sesi VNC idle > 5 menit, menghentikan capture otomatis.")
                    setVncSessionActive(false)
                    break
                }
                if (captureInFlight.get() && now - captureStartedAtMs > CAPTURE_WATCHDOG_MS) {
                    Log.w(TAG, "VNC capture callback timeout > ${CAPTURE_WATCHDOG_MS}ms; mereset captureInFlight.")
                    captureInFlight.set(false)
                }
                if (captureInFlight.compareAndSet(false, true)) {
                    captureStartedAtMs = now
                    captureSingleFrame(maxWidth, quality) { bytes, w, h ->
                        captureInFlight.set(false)
                        if (bytes != null && bytes.isNotEmpty() && shouldDeliverFrame(bytes)) {
                            onFrameReady(bytes, w, h)
                        }
                    }
                }
                delay(intervalMs)
            }
        }
    }

    fun stopCapture() {
        captureJob?.cancel()
        captureJob = null
        captureInFlight.set(false)
        consecutiveBlackFrames = 0
        hasDeliveredNonBlackFrame = false
        setVncSessionActive(false)
    }

    private fun captureSingleFrame(maxWidth: Int, quality: Int, onDone: (ByteArray?, Int, Int) -> Unit) {
        val acc = KioskAccessibilityService.weakInstance?.get()
        if (acc != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            acc.captureScreenJpeg(maxWidth, quality) { bytes, w, h ->
                if (bytes != null && bytes.isNotEmpty()) {
                    onDone(bytes, w, h)
                } else {
                    captureViaPixelCopy(maxWidth, quality, onDone)
                }
            }
            return
        }

        captureViaPixelCopy(maxWidth, quality, onDone)
    }

    private fun captureViaPixelCopy(maxWidth: Int, quality: Int, onDone: (ByteArray?, Int, Int) -> Unit) {
        val activity = activityProvider()
        if (activity == null) {
            onDone(null, 0, 0)
            return
        }

        activity.runOnUiThread {
            if (activity.isFinishing || activity.isDestroyed) {
                onDone(null, 0, 0)
                return@runOnUiThread
            }
            val window = activity.window
            val decor = window?.decorView
            if (window == null || decor == null || decor.width <= 0 || decor.height <= 0) {
                onDone(null, 0, 0)
                return@runOnUiThread
            }
            val w = decor.width
            val h = decor.height
            val targetW = w.coerceAtMost(maxWidth.coerceAtLeast(320))
            val targetH = ((h.toFloat() / w.coerceAtLeast(1)) * targetW).toInt().coerceAtLeast(180)
            // GPU hardware downscaling directly into targetW x targetH avoids full-res bitmap allocation per frame
            val bitmap = Bitmap.createBitmap(targetW, targetH, Bitmap.Config.ARGB_8888)
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
                // Fallback Android 7 (API 24–25): render view hierarchy ke Canvas terskala
                try {
                    val canvas = Canvas(bitmap)
                    val scaleX = targetW.toFloat() / w.coerceAtLeast(1)
                    val scaleY = targetH.toFloat() / h.coerceAtLeast(1)
                    canvas.scale(scaleX, scaleY)
                    decor.draw(canvas)
                    drawTextureViewsOntoCanvas(decor, decor, canvas, scaleX, scaleY)
                    scope.launch(Dispatchers.Default) {
                        try {
                            val out = ByteArrayOutputStream()
                            bitmap.compress(Bitmap.CompressFormat.JPEG, quality.coerceIn(30, 90), out)
                            onDone(out.toByteArray(), targetW, targetH)
                        } finally {
                            bitmap.recycle()
                        }
                    }
                } catch (_: Throwable) {
                    bitmap.recycle()
                    onDone(null, 0, 0)
                }
                return@runOnUiThread
            }
            try {
                PixelCopy.request(window, bitmap, { copyResult ->
                    if (copyResult == PixelCopy.SUCCESS) {
                        scope.launch(Dispatchers.Default) {
                            try {
                                val out = ByteArrayOutputStream()
                                bitmap.compress(Bitmap.CompressFormat.JPEG, quality.coerceIn(30, 90), out)
                                onDone(out.toByteArray(), targetW, targetH)
                            } finally {
                                bitmap.recycle()
                            }
                        }
                    } else {
                        bitmap.recycle()
                        onDone(null, 0, 0)
                    }
                }, mainHandler)
            } catch (_: Throwable) {
                bitmap.recycle()
                onDone(null, 0, 0)
            }
        }
    }

    private fun shouldDeliverFrame(jpegBytes: ByteArray): Boolean {
        if (!hasDeliveredNonBlackFrame) {
            if (!isSolidBlackJpeg(jpegBytes)) {
                hasDeliveredNonBlackFrame = true
                consecutiveBlackFrames = 0
            }
            return true
        }
        if (isSolidBlackJpeg(jpegBytes)) {
            consecutiveBlackFrames++
            // Tahan maksimal 3 frame hitam berturut-turut agar flicker/overlay sesaat tidak menimpa UI valid
            if (consecutiveBlackFrames <= MAX_TRANSIENT_BLACK_FRAMES) {
                return false
            }
        } else {
            consecutiveBlackFrames = 0
        }
        return true
    }

    private fun isSolidBlackJpeg(jpegBytes: ByteArray): Boolean {
        // JPEG solid-black biasanya berukuran sangat kecil; decode downsample cepat untuk verifikasi 16 titik
        val opts = BitmapFactory.Options().apply { inSampleSize = 8 }
        val bmp = BitmapFactory.decodeByteArray(jpegBytes, 0, jpegBytes.size, opts) ?: return false
        return try {
            val w = bmp.width
            val h = bmp.height
            if (w <= 0 || h <= 0) return false
            for (gx in 1..4) {
                for (gy in 1..4) {
                    val pixel = bmp.getPixel((w * gx) / 5, (h * gy) / 5)
                    if (Color.red(pixel) > 6 || Color.green(pixel) > 6 || Color.blue(pixel) > 6) {
                        return false
                    }
                }
            }
            true
        } finally {
            bmp.recycle()
        }
    }

    private fun executeTap(normX: Float, normY: Float) {
        val acc = KioskAccessibilityService.weakInstance?.get()
        if (acc != null && acc.performTap(normX, normY)) return

        val activity = activityProvider() ?: return
        activity.runOnUiThread {
            val decor = activity.window?.decorView ?: return@runOnUiThread
            val px = normX.coerceIn(0f, 1f) * decor.width
            val py = normY.coerceIn(0f, 1f) * decor.height
            val downTime = SystemClock.uptimeMillis()
            val down = MotionEvent.obtain(downTime, downTime, MotionEvent.ACTION_DOWN, px, py, 0)
            val up = MotionEvent.obtain(downTime, downTime + 40L, MotionEvent.ACTION_UP, px, py, 0)
            decor.dispatchTouchEvent(down)
            decor.dispatchTouchEvent(up)
            down.recycle()
            up.recycle()
        }
    }

    private fun executeSwipe(x1: Float, y1: Float, x2: Float, y2: Float, durationMs: Long) {
        val acc = KioskAccessibilityService.weakInstance?.get()
        if (acc != null && acc.performSwipe(x1, y1, x2, y2, durationMs)) return

        val activity = activityProvider() ?: return
        activity.runOnUiThread {
            val decor = activity.window?.decorView ?: return@runOnUiThread
            val sx = x1.coerceIn(0f, 1f) * decor.width
            val sy = y1.coerceIn(0f, 1f) * decor.height
            val ex = x2.coerceIn(0f, 1f) * decor.width
            val ey = y2.coerceIn(0f, 1f) * decor.height
            val downTime = SystemClock.uptimeMillis()
            val steps = 8
            val down = MotionEvent.obtain(downTime, downTime, MotionEvent.ACTION_DOWN, sx, sy, 0)
            decor.dispatchTouchEvent(down)
            down.recycle()
            for (i in 1..steps) {
                val t = i.toFloat() / steps
                val mx = sx + (ex - sx) * t
                val my = sy + (ey - sy) * t
                val move = MotionEvent.obtain(downTime, downTime + (durationMs * i / steps), MotionEvent.ACTION_MOVE, mx, my, 0)
                decor.dispatchTouchEvent(move)
                move.recycle()
            }
            val up = MotionEvent.obtain(downTime, downTime + durationMs, MotionEvent.ACTION_UP, ex, ey, 0)
            decor.dispatchTouchEvent(up)
            up.recycle()
        }
    }

    private fun executeKey(key: String) {
        val upper = key.uppercase()
        if (upper == "HOME") {
            KioskAccessibilityService.suppressAutoReturnFor(30_000L)
        }
        val acc = KioskAccessibilityService.weakInstance?.get()
        if (upper in setOf("BACK", "HOME", "RECENTS") && acc != null) {
            if (acc.performGlobalNav(key)) return
        }
        if (upper == "HOME") {
            activityProvider()?.let { act ->
                runCatching {
                    val homeIntent = Intent(Intent.ACTION_MAIN).apply {
                        addCategory(Intent.CATEGORY_HOME)
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    act.startActivity(homeIntent)
                }
            }
            return
        }

        val keyCode = when (key.uppercase()) {
            "DPAD_UP" -> KeyEvent.KEYCODE_DPAD_UP
            "DPAD_DOWN" -> KeyEvent.KEYCODE_DPAD_DOWN
            "DPAD_LEFT" -> KeyEvent.KEYCODE_DPAD_LEFT
            "DPAD_RIGHT" -> KeyEvent.KEYCODE_DPAD_RIGHT
            "DPAD_CENTER" -> KeyEvent.KEYCODE_DPAD_CENTER
            "BACK" -> KeyEvent.KEYCODE_BACK
            "HOME" -> KeyEvent.KEYCODE_HOME
            else -> return
        }

        val activity = activityProvider() ?: return
        activity.runOnUiThread {
            activity.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, keyCode))
            activity.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, keyCode))
        }
    }

    private fun drawTextureViewsOntoCanvas(
        root: View,
        current: View,
        canvas: Canvas,
        scaleX: Float,
        scaleY: Float
    ) {
        if (current.visibility != View.VISIBLE || current.width <= 0 || current.height <= 0) return
        if (current is TextureView && current.isAvailable) {
            val scaledW = (current.width * scaleX).toInt().coerceAtLeast(1)
            val scaledH = (current.height * scaleY).toInt().coerceAtLeast(1)
            val texBmp = runCatching { current.getBitmap(scaledW, scaledH) }.getOrNull()
            if (texBmp != null) {
                try {
                    val rootLoc = IntArray(2)
                    val targetLoc = IntArray(2)
                    root.getLocationOnScreen(rootLoc)
                    val container = findZoneContainer(current)
                    container.getLocationOnScreen(targetLoc)
                    val dstX = (targetLoc[0] - rootLoc[0]).toFloat()
                    val dstY = (targetLoc[1] - rootLoc[1]).toFloat()
                    val dstW = container.width.toFloat().coerceAtLeast(1f)
                    val dstH = container.height.toFloat().coerceAtLeast(1f)

                    val bmpW = texBmp.width
                    val bmpH = texBmp.height
                    val bmpRatio = bmpW.toFloat() / bmpH.coerceAtLeast(1)
                    val dstRatio = dstW / dstH
                    val srcRect = if (bmpRatio > dstRatio) {
                        val cropW = (bmpH * dstRatio).toInt().coerceIn(1, bmpW)
                        val left = (bmpW - cropW) / 2
                        Rect(left, 0, left + cropW, bmpH)
                    } else {
                        val cropH = (bmpW / dstRatio).toInt().coerceIn(1, bmpH)
                        val top = (bmpH - cropH) / 2
                        Rect(0, top, bmpW, top + cropH)
                    }
                    canvas.drawBitmap(
                        texBmp,
                        srcRect,
                        RectF(dstX, dstY, dstX + dstW, dstY + dstH),
                        null
                    )
                } finally {
                    texBmp.recycle()
                }
            }
            return
        }
        if (current is ViewGroup) {
            for (i in 0 until current.childCount) {
                drawTextureViewsOntoCanvas(root, current.getChildAt(i), canvas, scaleX, scaleY)
            }
        }
    }

    private fun findZoneContainer(view: View): View {
        var p = view.parent as? View
        while (p != null) {
            if (p is com.dkaapis.sigma.presentation.player.canvas.ZoneContainerView ||
                p is androidx.media3.ui.PlayerView
            ) {
                return p
            }
            p = p.parent as? View
        }
        return (view.parent as? View) ?: view
    }

    companion object {
        private const val TAG = "VncRemoteController"
        private const val IDLE_TIMEOUT_MS = 5 * 60 * 1000L
        private const val CAPTURE_WATCHDOG_MS = 2_500L
        private const val MAX_TRANSIENT_BLACK_FRAMES = 3

        @Volatile
        var isVncSessionActive: Boolean = false
            private set

        @Volatile
        var onVncSessionChanged: ((Boolean) -> Unit)? = null

        private fun setVncSessionActive(active: Boolean) {
            if (isVncSessionActive == active) return
            isVncSessionActive = active
            onVncSessionChanged?.invoke(active)
        }
    }
}
