package app.binbo.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder

private const val CHANNEL = "transfers"

/**
 * Does no work itself. While it runs, Android leaves the app and its rclone process
 * alone, so copies carry on with the screen off.
 */
class TransferService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val channel = NotificationChannel(CHANNEL, "Background work", NotificationManager.IMPORTANCE_LOW)
    getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    val notification = Notification.Builder(this, CHANNEL)
      .setContentTitle("Binbo is working")
      .setSmallIcon(android.R.drawable.stat_sys_upload)
      .build()
    startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
    return START_NOT_STICKY
  }

  // Android 15 allows this kind of service a few hours a day.
  override fun onTimeout(startId: Int, fgsType: Int) = stopSelf()
}
