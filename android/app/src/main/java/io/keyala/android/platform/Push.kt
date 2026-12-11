package io.keyala.android.platform

import android.Manifest
import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import io.keyala.android.BuildConfig
import io.keyala.android.MainActivity
import io.keyala.android.R
import io.keyala.android.clearOrphanedStatementDownloads
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.tasks.await

object PushTokens {
    internal val latest = MutableStateFlow<String?>(null)
    val flow = latest.asStateFlow()
}
class KeyalaApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        clearOrphanedStatementDownloads(this)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel("keyala_requests", getString(R.string.notifications), NotificationManager.IMPORTANCE_HIGH))
        if (listOf(BuildConfig.FIREBASE_APP_ID, BuildConfig.FIREBASE_API_KEY,
                BuildConfig.FIREBASE_PROJECT_ID, BuildConfig.FIREBASE_SENDER_ID).all { it.isNotBlank() }) {
            FirebaseApp.initializeApp(this, FirebaseOptions.Builder().setApplicationId(BuildConfig.FIREBASE_APP_ID)
                .setApiKey(BuildConfig.FIREBASE_API_KEY).setProjectId(BuildConfig.FIREBASE_PROJECT_ID)
                .setGcmSenderId(BuildConfig.FIREBASE_SENDER_ID).build())
        }
    }
}
suspend fun pushToken(context: Context): String? {
    if (FirebaseApp.getApps(context).isEmpty()) return null
    if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(context,
            Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return null
    return FirebaseMessaging.getInstance().token.await().also { PushTokens.latest.value = it }
}
suspend fun clearPush(context: Context) {
    PushTokens.latest.value = null
    context.getSystemService(NotificationManager::class.java).cancelAll()
    if (FirebaseApp.getApps(context).isNotEmpty()) FirebaseMessaging.getInstance().deleteToken().await()
}
class KeyalaMessagingService : FirebaseMessagingService() {
    override fun onNewToken(token: String) { PushTokens.latest.value = token }
    override fun onMessageReceived(message: RemoteMessage) {
        val vault = SessionVault(this)
        if (!pushSessionMatches(vault.load(vault.server), message.data["session_tag"])) return
        if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(this,
                Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
        val requestID = message.data["request_id"]?.takeIf { it.matches(Regex("req_[A-Za-z0-9_-]{1,96}")) }
        val intent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            requestID?.let { putExtra("request_id", it) }
        }
        val id = requestID?.hashCode() ?: 0
        val pending = PendingIntent.getActivity(this, id, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        // Push content is never trusted as review data; the app fetches the current request after opening.
        val notification = NotificationCompat.Builder(this, "keyala_requests")
            .setSmallIcon(R.drawable.ic_notification).setContentTitle("Keyala")
            .setContentText(getString(R.string.notification_body)).setContentIntent(pending)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE).setAutoCancel(true).build()
        getSystemService(NotificationManager::class.java).notify(id, notification)
    }
}
