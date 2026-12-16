package io.keyala.android

import androidx.compose.ui.res.stringResource
import androidx.activity.compose.BackHandler
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.serialization.json.*
import java.text.NumberFormat
import java.time.Duration
import java.time.Instant
import java.util.Locale

internal const val usageConnectionsPath = "/v1/me/usage-connections"

internal fun JsonObject.hasCapability(capability: String): Boolean =
    (get("capabilities") as? JsonArray)?.contains(JsonPrimitive(capability)) == true

internal fun snapshotAmount(snapshot: JsonObject, field: String, locale: Locale): String? {
    val amount = snapshot.decimal(field)?.takeIf { it.signum() >= 0 && it <= 1_000_000_000_000_000L.toBigDecimal() }
        ?.stripTrailingZeros() ?: return null
    return when (snapshot.text("unit")) {
        "usd" -> "USD " + amount.toPlainString()
        "characters" -> amount.takeIf { it.scale() <= 0 }?.let { NumberFormat.getIntegerInstance(locale).format(it) }
        else -> null
    }
}

internal fun staleSnapshot(syncedAt: String, now: Instant = Instant.now()): Boolean =
    runCatching { Duration.between(Instant.parse(syncedAt), now) > Duration.ofHours(24) }.getOrDefault(false)

@Composable internal fun ProviderConnections(vm: KeyalaViewModel, verify: suspend () -> Boolean, close: () -> Unit) {
    val keys by vm.keys.collectAsStateWithLifecycle()
    val providers by vm.providers.collectAsStateWithLifecycle()
    val connections by vm.usageConnections.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val refresh by vm.walletRefresh.collectAsStateWithLifecycle()
    var keyId by remember { mutableStateOf<String?>(null) }
    var disconnect by remember { mutableStateOf<JsonObject?>(null) }
    LaunchedEffect(vm, refresh) { vm.loadProviders(); vm.loadUsageConnections() }
    FlowTitle(t(Text.ProviderConnections), close)
    Hint(t(Text.ProviderObservations))
    val supported = providers.filter { it.hasCapability("usage_connection") }.map { it.text("id") }.toSet()
    val activeConnections = connections.filter { connection -> keys.any { it.text("id") == connection.text("key_id") } }
    val connected = activeConnections.map { it.text("key_id") }.toSet()
    val choices = keys.filter { it.text("status") == "active" && it.text("vendor") in supported && it.text("id") !in connected }
    if (choices.isEmpty() && activeConnections.isEmpty()) Hint(t(Text.NoProviderKeys))
    if (choices.isNotEmpty()) {
        Panel { choices.forEach { key ->
            val provider = providers.find { it.text("id") == key.text("vendor") }?.text("name").orEmpty()
            PanelRow(provider, keyLabel(key), if (key.text("id") == keyId) "✓" else "", key.text("vendor")) { keyId = key.text("id") }
            if (key.text("vendor") == "elevenlabs") Hint(stringResource(R.string.elevenlabs_speech))
        } }
        Hint(t(Text.ProviderConsent))
        Action(Text.EnableConnection, !busy && choices.any { it.text("id") == keyId }) {
            val selected = keyId ?: return@Action
            vm.changeUsageConnection("POST", usageConnectionsPath, json("key_id" to selected), verify) { keyId = null }
        }
    }
    activeConnections.forEach { connection ->
        ProviderSnapshot(connection, providers) {
            Action(Text.SyncConnection, !busy) {
                vm.changeUsageConnection("POST", "$usageConnectionsPath/${connection.text("id")}/sync", verify = verify)
            }
            Action(Text.DisconnectConnection, !busy) { disconnect = connection }
        }
    }
    disconnect?.let { connection ->
        ConfirmDialog(Text.DisconnectConnection, Text.DisconnectHint, { disconnect = null }) {
            vm.changeUsageConnection("DELETE", "$usageConnectionsPath/${connection.text("id")}", verify = verify) { disconnect = null }
        }
    }
}

@Composable internal fun ProviderSnapshot(
    connection: JsonObject,
    providers: List<JsonObject>,
    actions: @Composable () -> Unit = {},
) {
    val vendor = connection.text("vendor")
    val provider = providers.find { it.text("id") == vendor }?.text("name").orEmpty().ifBlank { vendor }
    val latest = connection["latest"] as? JsonObject
    val locale = androidx.compose.ui.platform.LocalConfiguration.current.locales[0]
    Receipt {
        Headline(provider)
        if (vendor == "elevenlabs") Hint(stringResource(R.string.elevenlabs_speech))
        val label = listOf(connection.text("key_name"), connection.text("key_last4").takeIf(String::isNotBlank)?.let { "••••$it" }.orEmpty())
            .filter(String::isNotBlank).joinToString(" ")
        if (label.isNotBlank()) Field(Text.ApiKey, label)
        val scope = when (connection.text("scope")) {
            "account" -> Text.ProviderAccountScope
            "key" -> Text.ProviderKeyScope
            else -> Text.UnknownCost
        }
        Field(Text.StatementScope, t(scope))
        if (scope == Text.ProviderAccountScope) Hint(t(Text.ProviderAccountHint))
        if (latest == null) Hint(t(Text.ProviderNeverSynced)) else {
            val synced = latest.text("synced_at")
            Field(Text.ProviderSynced, synced)
            if (staleSnapshot(synced)) Hint(t(Text.ProviderStale))
            latest.text("source").takeIf(String::isNotBlank)?.let { Field(Text.ProviderSource, it) }
            val units = when (latest.text("unit")) {
                "usd" -> "USD"
                "characters" -> t(Text.ProviderCharacters)
                else -> t(Text.UnknownCost)
            }
            Field(Text.ProviderUnit, units)
            when (latest.text("unit")) {
                "usd" -> Hint(t(Text.ProviderCumulative))
                "characters" -> Hint(t(Text.ProviderSubscription))
            }
            Hint(t(Text.ProviderTokenConversion))
            listOf(Text.ProviderUsed to "used", Text.ProviderLimit to "limit", Text.ProviderRemaining to "remaining").forEach { (label, key) ->
                Field(label, snapshotAmount(latest, key, locale) ?: t(Text.UnknownCost))
            }
            latest.text("reset_at").takeIf(String::isNotBlank)?.let { Field(Text.ProviderReset, it) }
        }
        actions()
    }
}
