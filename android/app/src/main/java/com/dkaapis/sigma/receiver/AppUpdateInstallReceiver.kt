package com.dkaapis.sigma.receiver

import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import android.widget.Toast
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.dkaapis.sigma.DkaSignageApp
import com.dkaapis.sigma.presentation.player.PlayerActivity
import com.dkaapis.sigma.service.PlayerForegroundService
import java.io.File

class AppUpdateInstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirmationIntent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                confirmationIntent?.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (confirmationIntent != null) {
                    launchOrNotify(
                        context,
                        confirmationIntent,
                        notificationId = 4110,
                        title = "Konfirmasi Pembaruan HNDSigma",
                        message = "Ketuk untuk melanjutkan pemasangan pembaruan aplikasi."
                    )
                }
            }
            PackageInstaller.STATUS_SUCCESS -> {
                onInstallSuccess(context, intent)
            }
            else -> {
                val message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE).orEmpty()
                onInstallFailure(context, intent, status, message)
            }
        }
    }

    private fun onInstallSuccess(context: Context, intent: Intent) {
        Log.i(TAG, "OTA APK berhasil dipasang")
        intent.getStringExtra(EXTRA_APK_PATH)?.let { File(it).delete() }
        runCatching {
            ContextCompat.startForegroundService(
                context.applicationContext,
                Intent(context.applicationContext, PlayerForegroundService::class.java)
            )
        }
        launchOrNotify(
            context,
            Intent(context, PlayerActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK),
            notificationId = 4111,
            title = "Pembaruan HNDSigma Selesai",
            message = "Ketuk untuk membuka kembali layar signage."
        )
    }

    private fun launchOrNotify(
        context: Context,
        targetIntent: Intent,
        notificationId: Int,
        title: String,
        message: String
    ) {
        val launched = runCatching { context.startActivity(targetIntent) }.isSuccess
        if (launched) return
        Log.w(TAG, "startActivity diblokir BAL; menampilkan notifikasi fallback ($title)")
        runCatching {
            val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
            val pi = PendingIntent.getActivity(context, notificationId, targetIntent, piFlags)
            val notification = NotificationCompat.Builder(context, DkaSignageApp.CHANNEL_ID)
                .setSmallIcon(android.R.drawable.stat_sys_download_done)
                .setContentTitle(title)
                .setContentText(message)
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setAutoCancel(true)
                .setContentIntent(pi)
                .build()
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            nm?.notify(notificationId, notification)
        }
    }

    private fun onInstallFailure(context: Context, intent: Intent, status: Int, message: String) {
        Log.e(TAG, "Pemasangan OTA gagal (status=$status): $message")
        intent.getStringExtra(EXTRA_APK_PATH)?.let { File(it).delete() }
        Toast.makeText(context, "Pembaruan aplikasi gagal dipasang: $message", Toast.LENGTH_LONG).show()
    }

    companion object {
        const val EXTRA_APK_PATH = "apk_path"
        private const val TAG = "AppUpdateInstaller"
    }
}
