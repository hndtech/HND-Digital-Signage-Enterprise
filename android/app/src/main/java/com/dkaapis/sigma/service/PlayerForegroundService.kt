package com.dkaapis.sigma.service

import android.app.Activity
import android.app.AlarmManager
import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.dkaapis.sigma.DkaSignageApp
import com.dkaapis.sigma.data.grpc.GrpcChannelFactory
import com.dkaapis.sigma.data.local.ManifestStorage
import com.dkaapis.sigma.data.local.MediaDiskCache
import com.dkaapis.sigma.data.local.PlayerSettingsStorage
import com.dkaapis.sigma.data.local.TokenStorage
import com.dkaapis.sigma.presentation.player.PlayerActivity
import com.dkaapis.sigma.presentation.player.stream.OnDeviceEventListener
import com.dkaapis.sigma.presentation.player.stream.PlayerStreamManager
import com.dkaapis.sigma.presentation.player.stream.model.ChunkProgressModel
import com.dkaapis.sigma.presentation.player.stream.model.QueueCallEventModel
import com.dkaapis.sigma.presentation.player.telemetry.PlayerDeviceCommandHandler
import com.dkaapis.sigma.presentation.player.telemetry.PlayerScreenshotHelper
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import signage.distribution.v1.stream.StreamCommon
import java.lang.ref.WeakReference

class PlayerForegroundService : Service() {

    private val screenWakeReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val action = intent.action ?: return
            if (action != Intent.ACTION_SCREEN_ON && action != Intent.ACTION_USER_PRESENT) return
            if (!PlayerSettingsStorage(applicationContext).isKioskModeEnabled()) return
            if (activeActivityRef?.get() == null) {
                Log.i(TAG, "Layar TV menyala ($action) dengan Mode Kiosk aktif; meluncurkan PlayerActivity...")
                launchPlayerFromBackground(applicationContext)
            }
        }
    }

    override fun onCreate() {
        super.onCreate()
        Log.i(TAG, "PlayerForegroundService dimulai (persistent remote & VNC)")
        startForegroundNotificationSafe()
        ensureStreamManager(applicationContext)
        runCatching {
            val filter = IntentFilter().apply {
                addAction(Intent.ACTION_SCREEN_ON)
                addAction(Intent.ACTION_USER_PRESENT)
            }
            ContextCompat.registerReceiver(
                this,
                screenWakeReceiver,
                filter,
                ContextCompat.RECEIVER_NOT_EXPORTED
            )
        }.onFailure {
            Log.w(TAG, "Gagal mendaftarkan screenWakeReceiver: ${it.message}")
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startForegroundNotificationSafe()
        val manager = ensureStreamManager(applicationContext)
        val deviceId = TokenStorage(applicationContext).getDeviceId().orEmpty()
        if (deviceId.isNotBlank()) {
            manager.startStream(deviceId) {
                onConnectedCallback?.invoke()
            }
        }
        return START_STICKY
    }

    private fun startForegroundNotificationSafe() {
        try {
            val notification: Notification = NotificationCompat.Builder(this, DkaSignageApp.CHANNEL_ID)
                .setContentTitle("HNDSigma Digital Signage")
                .setContentText("Layanan remote & koneksi display aktif")
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setPriority(NotificationCompat.PRIORITY_LOW)
                .setOngoing(true)
                .build()

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                try {
                    startForeground(101, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
                } catch (e: Throwable) {
                    Log.w(TAG, "Fallback startForeground tanpa type specialUse: ${e.message}")
                    startForeground(101, notification)
                }
            } else {
                startForeground(101, notification)
            }
        } catch (t: Throwable) {
            Log.e(TAG, "Gagal menjalankan startForeground (layanan tetap berjalan normal): ${t.message}")
        }
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        super.onTaskRemoved(rootIntent)
        Log.i(TAG, "Task dihapus dari Recents; menjadwalkan PlayerForegroundService agar tetap hidup.")
        runCatching {
            val restartIntent = Intent(applicationContext, PlayerForegroundService::class.java)
            val piFlags = PendingIntent.FLAG_ONE_SHOT or
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
            val pi = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                PendingIntent.getForegroundService(applicationContext, 4101, restartIntent, piFlags)
            } else {
                PendingIntent.getService(applicationContext, 4101, restartIntent, piFlags)
            }
            val am = getSystemService(Context.ALARM_SERVICE) as? AlarmManager
            am?.set(AlarmManager.RTC_WAKEUP, System.currentTimeMillis() + 500L, pi)
        }
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        Log.w(TAG, "ForegroundService onTimeout (type=$fgsType); menjadwalkan restart aman...")
        runCatching {
            val restartIntent = Intent(applicationContext, PlayerForegroundService::class.java)
            val piFlags = PendingIntent.FLAG_ONE_SHOT or
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
            val pi = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                PendingIntent.getForegroundService(applicationContext, 4103, restartIntent, piFlags)
            } else {
                PendingIntent.getService(applicationContext, 4103, restartIntent, piFlags)
            }
            val am = getSystemService(Context.ALARM_SERVICE) as? AlarmManager
            am?.set(AlarmManager.RTC_WAKEUP, System.currentTimeMillis() + 2000L, pi)
        }
        stopSelf()
    }

    override fun onDestroy() {
        super.onDestroy()
        runCatching { unregisterReceiver(screenWakeReceiver) }
        sharedStreamManager?.stopStream()
        sharedStreamManager = null
        sharedScope?.cancel()
        sharedScope = null
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        private const val TAG = "PlayerService"

        @Volatile private var sharedScope: CoroutineScope? = null
        @Volatile private var sharedStreamManager: PlayerStreamManager? = null
        @Volatile private var activeActivityRef: WeakReference<Activity>? = null
        @Volatile private var activeListener: OnDeviceEventListener? = null
        @Volatile private var onConnectedCallback: (() -> Unit)? = null

        private val serviceListener = object : OnDeviceEventListener {
            override fun onChunkProgress(progress: ChunkProgressModel) {
                activeListener?.onChunkProgress(progress)
            }

            override fun onChunkComplete(fileName: String, totalChunks: Int) {
                activeListener?.onChunkComplete(fileName, totalChunks)
            }

            override fun onChunkCancelled(fileName: String) {
                activeListener?.onChunkCancelled(fileName)
            }

            override fun onReloadManifest() {
                val listener = activeListener
                if (listener != null) {
                    listener.onReloadManifest()
                } else {
                    sharedAppContext?.let { launchPlayerFromBackground(it) }
                }
            }

            override fun onClearCache() {
                val listener = activeListener
                if (listener != null) {
                    listener.onClearCache()
                } else {
                    val ctx = sharedAppContext ?: return
                    runCatching {
                        MediaDiskCache(ctx).clearAllCache()
                        ManifestStorage(ctx).clear()
                    }
                    launchPlayerFromBackground(ctx)
                }
            }

            override fun onCaptureScreenshot() {
                val listener = activeListener
                if (listener != null) {
                    listener.onCaptureScreenshot()
                } else {
                    val ctx = sharedAppContext ?: return
                    val scope = sharedScope ?: return
                    val devId = TokenStorage(ctx).getDeviceId().orEmpty()
                    if (devId.isBlank()) return
                    KioskAccessibilityService.weakInstance?.get()?.captureScreenJpeg(1280, 80) { bytes, _, _ ->
                        if (bytes != null && bytes.isNotEmpty()) {
                            PlayerScreenshotHelper().uploadScreenshot(
                                scope = scope,
                                channelFactory = GrpcChannelFactory(ctx),
                                deviceId = devId,
                                imageBytes = bytes
                            ) {}
                        }
                    }
                }
            }

            override fun onReboot() {
                val listener = activeListener
                if (listener != null) {
                    listener.onReboot()
                } else {
                    sharedAppContext?.let { launchPlayerFromBackground(it) }
                }
            }

            override fun onUnpair() {
                val listener = activeListener
                if (listener != null) {
                    listener.onUnpair()
                } else {
                    val ctx = sharedAppContext ?: return
                    runCatching {
                        TokenStorage(ctx).clear()
                        ManifestStorage(ctx).clear()
                        sharedStreamManager?.stopStream()
                        ctx.stopService(Intent(ctx, PlayerForegroundService::class.java))
                    }
                }
            }

            override fun onScreenSleep() {
                val listener = activeListener
                if (listener != null) {
                    listener.onScreenSleep()
                } else {
                    sharedAppContext?.let { PlayerDeviceCommandHandler().trySetDisplayPowerByCec(it, turnOn = false) }
                }
            }

            override fun onScreenWake() {
                val listener = activeListener
                if (listener != null) {
                    listener.onScreenWake()
                } else {
                    sharedAppContext?.let {
                        PlayerDeviceCommandHandler().trySetDisplayPowerByCec(it, turnOn = true)
                        launchPlayerFromBackground(it)
                    }
                }
            }

            override fun onQueueCall(event: QueueCallEventModel) {
                activeListener?.onQueueCall(event)
            }

            override fun onQueueReset(targetQueueId: String, resetToNumber: String) {
                activeListener?.onQueueReset(targetQueueId, resetToNumber)
            }

            override fun onCounterStatusChanged(targetQueueId: String, counterName: String, status: String) {
                activeListener?.onCounterStatusChanged(targetQueueId, counterName, status)
            }
        }

        @Volatile private var sharedAppContext: Context? = null

        fun ensureStreamManager(context: Context): PlayerStreamManager {
            val appCtx = context.applicationContext
            sharedAppContext = appCtx
            sharedStreamManager?.let { return it }
            synchronized(this) {
                sharedStreamManager?.let { return it }
                val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
                sharedScope = scope
                val manager = PlayerStreamManager(
                    scope = scope,
                    channelFactory = GrpcChannelFactory(appCtx),
                    tokenStorage = TokenStorage(appCtx),
                    listener = serviceListener
                ).apply {
                    activeActivityProvider = { activeActivityRef?.get() }
                }
                sharedStreamManager = manager
                return manager
            }
        }

        fun attachActivity(
            activity: Activity,
            listener: OnDeviceEventListener,
            diagnosticsProvider: () -> StreamCommon.LiveDiagnostics,
            onConnected: () -> Unit
        ): PlayerStreamManager {
            activeActivityRef = WeakReference(activity)
            activeListener = listener
            onConnectedCallback = onConnected
            return ensureStreamManager(activity).apply {
                this.diagnosticsProvider = diagnosticsProvider
                this.activeActivityProvider = { activeActivityRef?.get() }
            }
        }

        fun detachActivity(activity: Activity) {
            if (activeActivityRef?.get() === activity) {
                activeActivityRef = null
                activeListener = null
                onConnectedCallback = null
                sharedStreamManager?.diagnosticsProvider = null
            }
        }

        private fun launchPlayerFromBackground(context: Context) {
            KioskAccessibilityService.weakInstance?.get()?.let { acc ->
                acc.launchPlayerIfNeeded()
                return
            }
            val intent = Intent(context, PlayerActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            }
            runCatching {
                context.startActivity(intent)
            }.onFailure { err ->
                Log.w(TAG, "Direct startActivity dari service diblokir (${err.message}); menjadwalkan Alarm fallback.")
            }
            runCatching {
                val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
                val pi = PendingIntent.getActivity(context, 4102, intent, piFlags)
                val am = context.getSystemService(Context.ALARM_SERVICE) as? AlarmManager
                am?.set(AlarmManager.RTC_WAKEUP, System.currentTimeMillis() + 300L, pi)
            }
        }
    }
}
