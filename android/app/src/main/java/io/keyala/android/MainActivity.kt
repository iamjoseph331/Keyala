package io.keyala.android

import android.Manifest
import android.content.Intent
import androidx.core.net.toUri
import android.os.Build
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.browser.customtabs.CustomTabsIntent
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.ViewModelProvider
import io.keyala.android.platform.Identity

class MainActivity : AppCompatActivity() {
    private lateinit var model: KeyalaViewModel
    private val permission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { model.completePermission() }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        model = ViewModelProvider(this)[KeyalaViewModel::class.java]
        val identity = Identity(this)
        setContent {
            DisplayPreferences {
                KeyalaApp(model, identity,
                    open = { url -> CustomTabsIntent.Builder().build().launchUrl(this, url.toUri()) },
                    notifications = { if (Build.VERSION.SDK_INT >= 33) permission.launch(Manifest.permission.POST_NOTIFICATIONS) else model.completePermission() })
            }
        }
        if (savedInstanceState == null) handle(intent)
    }
    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); setIntent(intent); handle(intent) }
    private fun handle(intent: Intent) {
        intent.getStringExtra(widgetTabExtra)?.takeIf { it == "wallet" || it == "inbox" }?.let {
            model.widgetTab.value = it
            intent.removeExtra(widgetTabExtra)
        }
        intent.getStringExtra("alert_grant")?.let {
            intent.removeExtra("alert_grant")
            if (it.matches(Regex("[A-Za-z0-9_-]{1,128}"))) model.alertGrant.value = it
        }
        intent.dataString?.let(model::receive)
        intent.getStringExtra("request_id")?.let {
            intent.removeExtra("request_id")
            model.showRequest(it)
        }
    }
    override fun onStart() { super.onStart(); if (::model.isInitialized) model.setForeground(true) }
    override fun onStop() { if (::model.isInitialized) model.setForeground(false); super.onStop() }
}
