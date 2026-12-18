package com.dkaapis.sigma.service

import android.app.Activity
import android.app.Notification
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import com.dkaapis.sigma.DkaSignageApp
import com.dkaapis.sigma.data.grpc.GrpcChannelFactory
import com.dkaapis.sigma.data.local.TokenStorage
import com.dkaapis.sigma.presentation.player.PlayerActivity
import com.dkaapis.sigma.presentation.player.stream.OnDeviceEventListener
import com.dkaapis.sigma.presentation.player.stream.PlayerStreamManager
import com.dkaapis.sigma.presentation.player.stream.model.EmergencyBroadcastPayload
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import signage.distribution.v1.stream.StreamCommon
import java.lang.ref.WeakReference

class PlayerForegroundService : Service() {

    override fun onCreate() {
        super.onCreate()
        Log.i(TAG, "PlayerForegroundService dimulai (persistent remote & VNC)")
        startForegroundNotificationSafe()
        ensureStreamManager(applicationContext)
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

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                try {
                    startForeground(101, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
                } catch (e: Throwable) {
                    Log.w(TAG, "Fallback startForeground tanpa type dataSync: ${e.message}")
                    startForeground(101, notification)
                }
            } else {
                startForeground(101, notification)
            }
        } catch (t: Throwable) {
            Log.e(TAG, "Gagal menjalankan startForeground (layanan tetap berjalan normal): ${t.message}")
        }
    }

    override fun onDestroy() {
        super.onDestroy()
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
            override fun onReloadManifest() {
                val listener = activeListener
                if (listener != null) {
                    listener.onReloadManifest()
                } else {
                    sharedAppContext?.let { launchPlayerFromBackground(it) }
                }
            }

            override fun onCaptureScreenshot() {
                activeListener?.onCaptureScreenshot()
            }

            override fun onClearCache() {
                activeListener?.onClearCache()
            }

            override fun onReboot() {
                val listener = activeListener
                if (listener != null) {
                    listener.onReboot()
                } else {
                    sharedAppContext?.let { launchPlayerFromBackground(it) }
                }
            }

            override fun onRemoteSleep(sleep: Boolean) {
                activeListener?.onRemoteSleep(sleep)
            }

            override fun onQueueCommand(
                command: String,
                queueId: String,
                ticketNum: String,
                counterNm: String,
                statusText: String
            ) {
                activeListener?.onQueueCommand(command, queueId, ticketNum, counterNm, statusText)
            }

            override fun onEmergencyBroadcast(payload: EmergencyBroadcastPayload) {
                activeListener?.onEmergencyBroadcast(payload)
            }

            override fun onUnpaired() {
                activeListener?.onUnpaired()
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
                sharedStreamManager?.diagnosticsProvider = null
            }
        }

        private fun launchPlayerFromBackground(context: Context) {
            runCatching {
                val intent = Intent(context, PlayerActivity::class.java).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                }
                context.startActivity(intent)
            }.onFailure { err ->
                Log.w(TAG, "Gagal membuka PlayerActivity dari service: ${err.message}")
            }
        }
    }
}
