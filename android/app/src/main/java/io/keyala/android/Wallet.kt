package io.keyala.android

import android.content.Intent
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.serialization.json.*

internal fun JsonObject.billingVendor() = text("billing_vendor").ifBlank { text("vendor") }
internal fun keyLabel(key: JsonObject) =
    listOf(key.text("name"), key.text("last4").takeIf(String::isNotBlank)?.let { "••••$it" }.orEmpty())
        .filter(String::isNotBlank).joinToString(" ").ifBlank { key.text("id") }

private val fallbackKeyProviders = listOf(
    json("id" to "openai", "name" to "OpenAI"),
    json("id" to "anthropic", "name" to "Anthropic"),
    json("id" to "openrouter", "name" to "OpenRouter"),
)

internal fun keyProviders(registry: List<JsonObject>) =
    if (registry.isEmpty()) fallbackKeyProviders
    else registry.filter { it.hasCapability("key_check") && it.text("id").isNotBlank() }

internal fun JsonObject.keyHint() =
    if (text("id") == "gemini") "AQ.Ab… or AIza…" else text("key_pattern_hint")

internal fun eligibleKeys(keys: List<JsonObject>, vendor: String) =
    keys.filter { it.text("vendor") == vendor && it.text("status") != "removed" }

internal data class WalletScope(val type: String, val id: String? = null, val vendor: String? = null)

@Composable internal fun WalletScreen(vm: KeyalaViewModel, verify: suspend () -> Boolean, open: (String) -> Unit, scan: () -> Unit, action: WalletAction?, consumed: () -> Unit, onNested: (Boolean) -> Unit) {
    val keys by vm.keys.collectAsStateWithLifecycle()
    val refresh by vm.walletRefresh.collectAsStateWithLifecycle()
    val providers by vm.providers.collectAsStateWithLifecycle()
    val connections by vm.usageConnections.collectAsStateWithLifecycle()
    val oauth by vm.oauth.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val metric by vm.walletMetric.collectAsStateWithLifecycle()
    var vendor by remember { mutableStateOf<String?>(null) }
    var project by remember { mutableStateOf<String?>(null) }
    var keyId by remember { mutableStateOf<String?>(null) }
    var editor by remember { mutableStateOf<String?>(null) }
    var rotate by remember { mutableStateOf(false) }
    var remove by remember { mutableStateOf(false) }
    var statements by remember { mutableStateOf(false) }
    var reload by remember { mutableIntStateOf(0) }
    val selected = keys.find { it.text("id") == keyId }
    val providerKeys = keys.filter { it.text("vendor") == vendor }
    val list by vm.providerList.collectAsStateWithLifecycle()
    val keyed = keys.vendors()
    val rows = list.visible(keyed)
    var editing by remember { mutableStateOf(false) }
    var removal by remember(vm.sessionRevision) { mutableStateOf<ProviderRemoval?>(null) }
    var computer by remember { mutableStateOf(false) }
    val providerLabel: (String) -> String = { id -> providers.find { it.text("id") == id }?.text("name").orEmpty().ifBlank { providerTitle(id) } }
    val scope = when {
        selected != null -> WalletScope("key", keyId, vendor)
        project != null -> WalletScope("project", project, vendor)
        vendor != null -> WalletScope("vendor", vendor, vendor)
        else -> WalletScope("all")
    }
    var usageSummary by remember(scope) { mutableStateOf<JsonObject?>(null) }
    val back = {
        when {
            statements -> statements = false
            keyId != null -> keyId = null
            project != null -> project = null
            else -> vendor = null
        }
    }
    LaunchedEffect(vm, refresh) { vm.loadProviders(); vm.loadUsageConnections() }
    LaunchedEffect(action) {
        when (action) {
            WalletAction.Add -> editor = "new"
            WalletAction.Statements -> statements = true
            null -> return@LaunchedEffect
        }
        consumed()
    }
    DisposableEffect(statements, vendor, editing) {
        onNested(statements || vendor != null || editing)
        onDispose { onNested(false) }
    }
    BackHandler(editing) { editing = false }
    BackHandler(statements || vendor != null, back)
    if (statements || vendor != null) TextButton(onClick = back) { Text(t(Text.Close)) }
    if (statements) {
        StatementScreen(vm, scope)
        return
    }
    val usageOnly = providers.find { it.text("id") == vendor }?.let {
        it.hasCapability("usage_connection") && !it.hasCapability("proxy")
    } == true
    if (vendor == "elevenlabs") Hint(stringResource(R.string.elevenlabs_speech))
    val addable = remember(providers) { keyProviders(providers) }
    val locale = LocalConfiguration.current.locales[0]
    if (!usageOnly) Segments(t(Text.WalletMoney), t(Text.WalletTokens), metric == WalletMetric.Usage) {
        vm.setWalletMetric(if (it) WalletMetric.Usage else WalletMetric.Money)
    }
    when {
        selected != null -> Receipt {
            Headline(keyLabel(selected))
            Field(Text.Vendor, providerLabel(selected.text("vendor")))
            if (selected.text("project").isNotBlank()) Field(Text.Project, selected.text("project"))
            if (selected.text("purpose").isNotBlank()) Field(Text.Purpose, selected.text("purpose"))
            Field(Text.Status, statusText(selected.text("status")))
            Field(Text.KeyVersion, selected.text("key_version"))
            Field(Text.KeyGrants, selected.text("grant_count"))
            Field(Text.LastUsed, selected.text("last_used_via_keyala_at").ifBlank { "—" })
            val check = selected.obj("check")
            Field(Text.LastChecked, listOf(statusText(check.text("result")), check.text("checked_at"), check.text("endpoint")).filter(String::isNotBlank).joinToString(" • "))
            Action(Text.CheckKey, !busy) { vm.mutate("POST", "/v1/me/keys/${selected.text("id")}/check", verify = verify) { reload++ } }
            Action(Text.Edit, !busy) { editor = "metadata" }
            Action(Text.RotateSecret, !busy) { rotate = true }
            Action(Text.Delete, !busy) { remove = true }
        }
        vendor != null -> {
            Headline(project ?: providerLabel(vendor!!))
            val direct = if (project == null) providerKeys.filter { it.text("project").isBlank() }
                         else providerKeys.filter { it.text("project") == project }
            if (project == null) providerKeys.map { it.text("project") }.filter(String::isNotBlank).distinct().sorted().forEach { label ->
                Receipt {
                    Text(label, style = MaterialTheme.typography.titleMedium)
                    Field(Text.Keys, providerKeys.count { it.text("project") == label }.toString())
                    TextButton(onClick = { project = label }) { Text(t(Text.Review)) }
                }
            }
            direct.forEach { stored -> Receipt {
                Text(keyLabel(stored), style = MaterialTheme.typography.titleMedium)
                Field(Text.Status, statusText(stored.text("status")))
                TextButton(onClick = { keyId = stored.text("id") }) { Text(t(Text.Review)) }
            } }
            if (providerKeys.isEmpty()) Hint(t(Text.Empty))
        }
        else -> {
            val stats = usageSummary?.obj("totals")
            Surface(Modifier.fillMaxWidth(), color = LocalAccent.current.deep, contentColor = Color.White,
                shape = RoundedCornerShape(20.dp)) {
                Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(t(if (metric == WalletMetric.Money) Text.KnownCost else Text.TotalTokens),
                        style = MaterialTheme.typography.labelLarge)
                    Text(stats?.let { metric.formatted(it, locale) } ?: "—", style = MaterialTheme.typography.headlineLarge)
                    if (metric == WalletMetric.Usage && stats != null) {
                        Field(Text.InputTokens, stats.tokens("input_tokens")?.toString() ?: "—")
                        Field(Text.OutputTokens, stats.tokens("output_tokens")?.toString() ?: "—")
                        if (stats.reportedUsageOnly()) Text(t(Text.ReportedUsageOnly), style = MaterialTheme.typography.bodySmall)
                    }
                    Text(t(Text.UsageSource), style = MaterialTheme.typography.bodySmall)
                }
            }
            if (keys.isEmpty()) Hint(t(Text.KeyPrivacy))
            val attention = keys.filter {
                it.text("status") !in listOf("", "active") || it.obj("check").text("result") !in listOf("", "valid", "ok")
            }
            if (attention.isNotEmpty()) Receipt {
                Headline(t(Text.Attention))
                attention.forEach { saved ->
                    TextButton(onClick = { vendor = saved.text("vendor"); project = saved.text("project").ifBlank { null }; keyId = saved.text("id") }) {
                        Text(keyLabel(saved))
                    }
                }
            }
            val historicVendors = usageSummary?.get("groups")?.objects().orEmpty().map { it.text("id") }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.provider_section), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                TextButton(onClick = { editing = !editing }) {
                    Text(if (editing) t(Text.Close) else stringResource(R.string.manage_providers))
                }
            }
            rows.forEachIndexed { index, id ->
                val provider = usageSummary?.get("groups")?.objects()?.find { it.text("id") == id }
                val count = keys.count { it.text("vendor") == id }
                if (!editing) {
                    Surface(onClick = { vendor = id }, shape = RoundedCornerShape(16.dp)) {
                        Row(Modifier.fillMaxWidth().padding(16.dp), verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            Column(Modifier.weight(1f)) {
                                Text(providerLabel(id), style = MaterialTheme.typography.titleMedium)
                                Hint(t(Text.Keys) + "  " + count)
                                if (id == "elevenlabs") Hint(stringResource(R.string.elevenlabs_speech))
                                if (metric == WalletMetric.Usage && provider != null) WalletMetricFields(metric, provider.obj("totals"))
                            }
                            if (metric == WalletMetric.Money) {
                                Text(provider?.let { metric.formatted(it.obj("totals"), locale) } ?: "—")
                            }
                            HomeIcon(R.drawable.ic_next)
                        }
                    }
                } else {
                    Receipt {
                        Text(providerLabel(id), style = MaterialTheme.typography.titleMedium)
                        Field(Text.Keys, count.toString())
                        Row {
                            TextButton(enabled = index > 0, onClick = { vm.saveProviders(list.move(id, -1, keyed)) }) {
                                Text(stringResource(R.string.move_up))
                            }
                            TextButton(enabled = index < rows.lastIndex, onClick = { vm.saveProviders(list.move(id, 1, keyed)) }) {
                                Text(stringResource(R.string.move_down))
                            }
                        }
                        TextButton(enabled = !busy, onClick = {
                            removal = ProviderRemoval(id, providerLabel(id), keys.filter { it.text("vendor") == id }, vm.sessionRevision)
                        }) { Text(stringResource(R.string.remove_provider), color = MaterialTheme.colorScheme.error) }
                    }
                }
            }
            if (editing) {
                val available = providers.map { it.text("id") } + ProviderList.defaults + list.order + historicVendors
                available.distinct().filter { it.isNotBlank() && it !in rows }.forEach { id ->
                    TextButton(onClick = { vm.saveProviders(list.add(id)) }) {
                        Text(stringResource(R.string.show_provider, providerLabel(id)))
                    }
                }
            }
        }
    }
    removal?.let { selection ->
        var input by remember(selection) { mutableStateOf("") }
        ReviewDialog(stringResource(R.string.remove_provider), { if (!busy) removal = null }) {
            if (selection.reviewed.isEmpty()) Hint(stringResource(R.string.hide_provider))
            else {
                Text(stringResource(R.string.remove_warning, selection.reviewed.size), color = MaterialTheme.colorScheme.error)
                selection.reviewed.forEach { Text(keyLabel(it)) }
            }
            Text(stringResource(R.string.type_provider, selection.title))
            OutlinedTextField(input, { input = it }, enabled = !busy, singleLine = true,
                label = { Text(t(Text.Vendor)) })
            Button(enabled = !busy && selection.confirms(input),
                colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.error),
                onClick = { vm.removeProvider(selection, input, verify) { removal = null } }) {
                Text(stringResource(R.string.remove_provider))
            }
        }
    }
    if (selected == null) TextButton(onClick = { computer = true }) { Text(stringResource(R.string.from_computer)) }
    if (computer) ReviewDialog(stringResource(R.string.from_computer), { computer = false }) {
        Hint(stringResource(R.string.computer_instructions))
        val context = LocalContext.current
        val address = vm.server.collectAsStateWithLifecycle().value + "/add-key"
        androidx.compose.foundation.text.selection.SelectionContainer { Text(address) }
        TextButton(onClick = {
            val share = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_TEXT, address)
            }
            context.startActivity(Intent.createChooser(share, null))
        }) { Text(stringResource(R.string.share_setup)) }
        Action(Text.Scan, !busy) { computer = false; scan() }
    }
    if (selected == null && vendor != null) Action(Text.AddKey, !busy && addable.isNotEmpty()) { editor = "new" }
    if ((vendor == null || vendor == "openrouter") && providers.any { item ->
        item.text("id") == "openrouter" && (item["capabilities"] as? JsonArray)?.contains(JsonPrimitive("oauth")) == true
    }) {
        Action(Text.OpenRouter, !busy) { vm.startOAuth(project, open) }
        Hint(t(Text.OAuthHint))
        oauth?.let { flow -> Receipt {
            Field(Text.Status, statusText(flow.text("status").ifBlank { "pending" }))
            if (flow.text("status") in listOf("", "pending")) TextButton(onClick = vm::cancelOAuth) { Text(t(Text.Cancel)) }
        } }
    }
    if (!usageOnly) {
        if (vendor != null) Action(Text.Statements) { statements = true }
        UsagePanel(vm, scope, metric, reload, refresh) { usageSummary = it }
    }
    val snapshots = connections.filter { connection -> keys.any { it.text("id") == connection.text("key_id") } }.filter {
        when (scope.type) {
            "vendor" -> it.text("vendor") == scope.id
            "key" -> it.text("key_id") == scope.id
            "project" -> providerKeys.any { saved -> saved.text("project") == scope.id && saved.text("id") == it.text("key_id") }
            else -> true
        }
    }
    if (snapshots.isNotEmpty()) {
        Headline(t(Text.ProviderSnapshots))
        Hint(t(Text.ProviderObservations))
        snapshots.forEach { ProviderSnapshot(it, providers) }
    }
    editor?.let { mode ->
        val editing = selected.takeIf { mode == "metadata" }
        KeyEditor(vm, verify, addable, vendor, project, editing) { editor = null; reload++ }
    }
    if (rotate && selected != null) RotateKey(vm, verify, selected) { rotate = false; reload++ }
    if (remove && selected != null) ConfirmDialog(Text.Delete, Text.NoKeyFallback, { remove = false }) {
        vm.mutate("DELETE", "/v1/me/keys/${selected.text("id")}", verify = verify) { remove = false; keyId = null; reload++ }
    }
}

@Composable private fun KeyEditor(
    vm: KeyalaViewModel,
    verify: suspend () -> Boolean,
    providers: List<JsonObject>,
    preferredVendor: String?,
    preferredProject: String?,
    existing: JsonObject?,
    dismiss: () -> Unit,
) {
    val busy by vm.busy.collectAsStateWithLifecycle()
    var vendor by remember { mutableStateOf(existing?.text("vendor") ?: preferredVendor?.takeIf { id -> providers.any { it.text("id") == id } } ?: providers.firstOrNull()?.text("id").orEmpty()) }
    var name by remember { mutableStateOf(existing?.text("name").orEmpty()) }
    var purpose by remember { mutableStateOf(existing?.text("purpose").orEmpty()) }
    var project by remember { mutableStateOf(existing?.text("project") ?: preferredProject.orEmpty()) }
    var secret by remember { mutableStateOf("") }
    ReviewDialog(t(if (existing == null) Text.AddKey else Text.Edit), dismiss) {
        if (existing == null) {
            providers.forEach { item ->
                Choice(item.text("name").ifBlank { item.text("id") }, vendor == item.text("id")) { vendor = item.text("id") }
            }
            Hint(providers.find { it.text("id") == vendor }?.keyHint().orEmpty())
            if (vendor == "elevenlabs") Hint(stringResource(R.string.elevenlabs_speech))
            SecretField(secret, { secret = it })
        }
        WalletInput(name, { name = it }, Text.KeyName)
        WalletInput(project, { project = it }, Text.Project)
        WalletInput(purpose, { purpose = it }, Text.Purpose)
        Hint(t(Text.KeyPrivacy))
        Action(Text.Save, !busy && name.trim().length in 1..60 && project.trim().length <= 60 && purpose.trim().length <= 200 && (existing != null || (secret.isNotBlank() && providers.any { it.text("id") == vendor }))) {
            val body = buildJsonObject {
                put("name", name.trim())
                put("purpose", purpose.trim().takeIf(String::isNotEmpty)?.let(::JsonPrimitive) ?: JsonNull)
                put("project", project.trim().takeIf(String::isNotEmpty)?.let(::JsonPrimitive) ?: JsonNull)
                if (existing == null) {
                    put("vendor", vendor)
                    put("api_key", secret.trim())
                }
            }
            if (existing == null) vm.mutate("POST", "/v1/me/keys", body, verify) { secret = ""; dismiss() }
            else vm.mutate("PATCH", "/v1/me/keys/${existing.text("id")}", body, verify) { dismiss() }
        }
    }
}

@Composable private fun RotateKey(vm: KeyalaViewModel, verify: suspend () -> Boolean, key: JsonObject, dismiss: () -> Unit) {
    val busy by vm.busy.collectAsStateWithLifecycle()
    var secret by remember { mutableStateOf("") }
    ReviewDialog(t(Text.RotateSecret), dismiss) {
        Text(keyLabel(key))
        SecretField(secret, { secret = it })
        Hint(t(Text.KeyPrivacy))
        Action(Text.Save, !busy && secret.isNotBlank()) {
            vm.mutate("PUT", "/v1/me/keys/${key.text("id")}/secret", json("api_key" to secret.trim()), verify) {
                secret = ""
                dismiss()
            }
        }
    }
}

@Composable internal fun WalletInput(value: String, change: (String) -> Unit, label: io.keyala.android.Text) {
    OutlinedTextField(value, change, Modifier.fillMaxWidth(), label = { Text(t(label)) }, singleLine = true)
}

@Composable private fun SecretField(secret: String, change: (String) -> Unit) {
    OutlinedTextField(secret, change, Modifier.fillMaxWidth(), label = { Text(t(Text.ApiKey)) }, singleLine = true,
        visualTransformation = PasswordVisualTransformation(), keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password))
}

@Composable internal fun Choice(label: String, checked: Boolean, choose: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(checked, role = Role.RadioButton, onClick = choose),
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
        RadioButton(checked, onClick = null)
        Text(label, Modifier.weight(1f))
    }
}

@Composable internal fun KeyPicker(
    keys: List<JsonObject>, vendor: String, current: String, dismiss: () -> Unit, selected: (String) -> Unit,
) {
    val eligible = eligibleKeys(keys, vendor)
    var id by remember(current, vendor) { mutableStateOf(current) }
    ReviewDialog(t(Text.ChooseKey), dismiss) {
        Field(Text.Billing, vendor)
        if (eligible.isEmpty()) Hint(t(Text.NoMatchingKeys))
        eligible.forEach { item -> Choice(keyLabel(item), id == item.text("id")) { id = item.text("id") } }
        Action(Text.ChooseKey, eligible.any { it.text("id") == id }) { selected(id) }
    }
}
