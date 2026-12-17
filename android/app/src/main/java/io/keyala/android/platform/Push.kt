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

internal fun Context.inboxPrefs() = getSharedPreferences("inbox", Context.MODE_PRIVATE)
internal fun Context.canNotify(): Boolean {
    val manager = getSystemService(NotificationManager::class.java)
    return manager.areNotificationsEnabled() &&
        manager.getNotificationChannel("keyala_requests")?.importance != NotificationManager.IMPORTANCE_NONE
}

object PushTokens {
    internal val latest = MutableStateFlow<String?>(null)
    val flow = latest.asStateFlow()
}
class KeyalaApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        io.keyala.android.restoreAppearance(this)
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
    if (!context.inboxPrefs().getBoolean("push", false) || FirebaseApp.getApps(context).isEmpty()) return null
    if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(context,
            Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return null
    FirebaseMessaging.getInstance().isAutoInitEnabled = true
    return FirebaseMessaging.getInstance().token.await().also { PushTokens.latest.value = it }
}
suspend fun clearPush(context: Context) {
    PushTokens.latest.value = null
    context.getSystemService(NotificationManager::class.java).cancelAll()
    if (FirebaseApp.getApps(context).isNotEmpty()) {
        FirebaseMessaging.getInstance().isAutoInitEnabled = false
        FirebaseMessaging.getInstance().deleteToken().await()
    }
}
// Launchers that support numbers sum active notification counts. Keep one
// alert per request, and include pending items that arrived without an alert.
internal fun Context.syncRequestBadges(unread: Set<String>, startedAt: Long) {
    if (!inboxPrefs().getBoolean("push", false) || !canNotify()) return
    val manager = getSystemService(NotificationManager::class.java)
    val active = manager.activeNotifications.filter { it.tag?.startsWith("req_") == true }
    val visible = active.filter { it.tag in unread }
    // A push arriving during this refresh can be newer than the pending list.
    active.filter { it.postTime < startedAt && it.tag !in unread }.forEach { manager.cancel(it.tag, it.id) }
    visible.forEachIndexed { index, alert ->
        val count = if (index == 0) unread.size - visible.size + 1 else 1
        if (alert.notification.number != count) {
            val updated = android.app.Notification.Builder.recoverBuilder(this, alert.notification)
                .setNumber(count).setOnlyAlertOnce(true).build()
            manager.notify(alert.tag, alert.id, updated)
        }
    }
}

internal fun acceptsCategory(category: String?, requests: Boolean, daily: Boolean) = when (category) {
    "KEYALA_ALERT" -> daily
    "KEYALA_REQUEST" -> requests
    else -> false
}

class KeyalaMessagingService : FirebaseMessagingService() {
    override fun onNewToken(token: String) { PushTokens.latest.value = token }
    override fun onMessageReceived(message: RemoteMessage) {
        if (!inboxPrefs().getBoolean("push", false) || !canNotify()) return
        val vault = SessionVault(this)
        if (!pushSessionMatches(vault.load(vault.server), message.data["session_tag"])) return
        if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(this,
                Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
        val category = message.data["category"]
        if (!acceptsCategory(category, inboxPrefs().getBoolean("requests", true), inboxPrefs().getBoolean("daily", true))) return
        val daily = category == "KEYALA_ALERT"
        val target = message.data[if (daily) "grant_id" else "request_id"] ?: return
        if (!target.matches(Regex("[A-Za-z0-9_-]{1,128}")) || (!daily && !target.startsWith("req_"))) return
        val requestID = target.takeUnless { daily }
        if (requestID != null && requestID in inboxPrefs().getStringSet("opened", emptySet()).orEmpty()) return
        val intent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            action = "io.keyala.android.$category.$target"
            putExtra("session_tag", message.data["session_tag"])
            putExtra(if (daily) "alert_grant" else "request_id", target)
        }
        val id = target.hashCode()
        val pending = PendingIntent.getActivity(this, id, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        // Push content is never trusted as review data; the app fetches the current request after opening.
        val notification = NotificationCompat.Builder(this, "keyala_requests")
            .setSmallIcon(R.drawable.ic_notification).setContentTitle("Keyala")
            .setContentText(getString(if (daily) R.string.hub_daily_body else R.string.notification_body)).setContentIntent(pending)
            .setNumber(1).setOnlyAlertOnce(true)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE).setAutoCancel(true).build()
        getSystemService(NotificationManager::class.java).notify(requestID ?: "daily_$target", id, notification)
    }
}
