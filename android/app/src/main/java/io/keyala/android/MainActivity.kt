package io.keyala.android

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.browser.customtabs.CustomTabsIntent
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.ViewModelProvider
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import io.keyala.android.platform.Identity

class MainActivity : FragmentActivity() {
    private lateinit var model: KeyalaViewModel
    private val permission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { model.setNotifications(true) }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        model = ViewModelProvider(this)[KeyalaViewModel::class.java]
        val identity = Identity(this)
        setContent {
            KeyalaApp(model, identity,
                scan = { GmsBarcodeScanning.getClient(this).startScan().addOnSuccessListener { it.rawValue?.let(model::receive) }.addOnFailureListener { model.error.value = "error_generic" } },
                open = { url -> CustomTabsIntent.Builder().build().launchUrl(this, Uri.parse(url)) },
                notifications = { if (Build.VERSION.SDK_INT >= 33) permission.launch(Manifest.permission.POST_NOTIFICATIONS) else model.setNotifications(true) })
        }
        handle(intent)
    }
    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); setIntent(intent); handle(intent) }
    private fun handle(intent: Intent) {
        intent.getStringExtra(widgetTabExtra)?.takeIf { it == "wallet" || it == "inbox" }?.let {
            model.widgetTab.value = it
            intent.removeExtra(widgetTabExtra)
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
