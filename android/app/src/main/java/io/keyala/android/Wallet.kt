package io.keyala.android

import androidx.compose.foundation.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.material3.Text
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
internal fun keyLabel(key: JsonObject): String {
    val name = key.text("name").trim()
    val suffix = "••••" + key.text("last4")
    if (key.text("last4").isBlank() || name.endsWith(suffix)) return name.ifBlank { key.text("id") }
    return "$name $suffix".trim()
}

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

@OptIn(ExperimentalMaterial3Api::class)
@Composable internal fun WalletScreen(vm: KeyalaViewModel, verify: suspend () -> Boolean, open: (String) -> Unit, scan: () -> Unit, scroll: ScrollState, snackbar: SnackbarHostState, action: WalletAction?, consumed: () -> Unit, onKeyAdded: () -> Unit, onNested: (Boolean) -> Unit) {
    val keys by vm.keys.collectAsStateWithLifecycle()
    val refresh by vm.walletRefresh.collectAsStateWithLifecycle()
    val providers by vm.providers.collectAsStateWithLifecycle()
    val connections by vm.usageConnections.collectAsStateWithLifecycle()
    val oauth by vm.oauth.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val metric by vm.walletMetric.collectAsStateWithLifecycle()
    var vendor by rememberSaveable { mutableStateOf<String?>(null) }
    var project by rememberSaveable { mutableStateOf<String?>(null) }
    var keyId by rememberSaveable { mutableStateOf<String?>(null) }
    var editor by rememberSaveable { mutableStateOf<String?>(null) }
    var rotate by remember { mutableStateOf(false) }
    var remove by remember { mutableStateOf(false) }
    var statements by rememberSaveable { mutableStateOf(false) }
    var reload by remember { mutableIntStateOf(0) }
    val selected = keys.find { it.text("id") == keyId }
    val providerKeys = keys.filter { it.text("vendor") == vendor }
    val list by vm.providerList.collectAsStateWithLifecycle()
    val keyed = keys.vendors()
    var editing by rememberSaveable { mutableStateOf(false) }
    var computer by rememberSaveable { mutableStateOf(false) }
    var usage by rememberSaveable { mutableStateOf(false) }
    var method by rememberSaveable { mutableStateOf<String?>(null) }
    var paste by rememberSaveable { mutableStateOf(false) }
    val providerLabel: (String) -> String = { id -> providers.find { it.text("id") == id }?.text("name").orEmpty().ifBlank { providerTitle(id) } }
    val scope = when {
        selected != null -> WalletScope("key", keyId, vendor)
        project != null -> WalletScope("project", project, vendor)
        vendor != null -> WalletScope("vendor", vendor, vendor)
        else -> WalletScope("all")
    }
    val nested = statements || vendor != null || editing || computer || paste || usage || editor == "metadata"
    val back: () -> Unit = {
        when {
            paste -> paste = false
            computer -> computer = false
            editor == "metadata" -> editor = null
            editing -> editing = false
            statements -> statements = false
            usage -> usage = false
            keyId != null -> keyId = null
            project != null -> project = null
            else -> vendor = null
        }
    }
    fun add(id: String? = null) { method = id; editor = "new" }
    LaunchedEffect(vm, refresh) { vm.loadProviders(); vm.loadUsageConnections() }
    LaunchedEffect(action) {
        when (action) {
            WalletAction.Add -> add()
            WalletAction.Statements -> statements = true
            WalletAction.Manage -> editing = true
            null -> return@LaunchedEffect
        }
        consumed()
    }
    DisposableEffect(nested) {
        onNested(nested)
        onDispose { onNested(false) }
    }
    LaunchedEffect(scope, usage, statements, editing, paste, computer, editor == "metadata") { scroll.scrollTo(0) }
    if (nested && !statements) DepthMotion(listOf(scope, paste, computer, usage, editing, editor == "metadata"), back)
    val addable = keyProviders(providers)
    if (paste || editor == "metadata") {
        FlowTitle(if (paste) stringResource(R.string.shell_add) else t(Text.Edit), back)
        KeyEditor(vm, verify, addable, method, project, if (paste) null else selected ?: return) {
            if (paste) onKeyAdded()
            paste = false; editor = null; reload++
        }
        return
    }
    if (computer) {
        FlowTitle(stringResource(R.string.from_computer), back)
        val context = LocalContext.current
        val address = vm.server.collectAsStateWithLifecycle().value + "/add-key"
        Panel {
            Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(address, style = MaterialTheme.typography.titleLarge)
                Hint(stringResource(R.string.computer_instructions))
                OutlinedButton(onClick = {
                    context.getSystemService(android.content.ClipboardManager::class.java)
                        .setPrimaryClip(android.content.ClipData.newPlainText("Keyala", address))
                }) { Text(stringResource(R.string.flow_copy)) }
            }
        }
        Action(Text.Scan, !busy) { computer = false; editor = null; scan() }
        return
    }
    if (statements) {
        StatementScreen(vm, scope, back, snackbar, scroll)
        return
    }
    if (usage) {
        FlowTitle(t(Text.Usage), back) {
            IconButton(onClick = { statements = true }) { HomeIcon(R.drawable.ic_receipt, t(Text.Statements)) }
        }
        UsagePanel(vm, scope, metric, reload, refresh)
        return
    }
    val locale = LocalConfiguration.current.locales[0]
    val period = remember(refresh) { walletPeriod(1) }
    val usageOnly = providers.find { it.text("id") == vendor }?.let {
        it.hasCapability("usage_connection") && !it.hasCapability("proxy")
    } == true
    val summary = if (!usageOnly && (keys.isNotEmpty() || vendor != null || editing)) usageData(vm, scope, period, reload, refresh) else null
    val groups = summary?.get("groups")?.objects().orEmpty()
    fun value(id: String) = groups.find { it.text("id") == id }?.let { metric.formatted(it.obj("totals"), locale) } ?: "—"
    fun unverified(key: JsonObject) = key.obj("check").text("result") !in listOf("valid", "ok")
    val visible = list.visible(keyed).filterNot { it in list.concealed }
    val rows = when (list.sort) {
        1 -> visible.sortedByDescending { id -> groups.find { it.text("id") == id }?.obj("totals")?.cost() }
        2 -> visible.sortedBy(providerLabel)
        else -> visible
    }
    if (editing) {
        FlowTitle(stringResource(R.string.flow_sort), back) {
            TextButton(onClick = back) { Text(stringResource(R.string.flow_done)) }
        }
        ShellSegments(listOf(stringResource(R.string.flow_custom), stringResource(R.string.flow_spend), stringResource(R.string.flow_name)), list.sort) {
            vm.saveProviders(list.copy(sort = it))
        }
        Panel {
            rows.forEachIndexed { index, id ->
                Column(Modifier.padding(horizontal = 12.dp)) {
                    PanelRow(providerLabel(id), vendor = id)
                    Row(Modifier.horizontalScroll(rememberScrollState())) {
                        if (list.sort == 0) {
                            TextButton(enabled = index > 0, onClick = { vm.saveProviders(list.moveVisible(rows, index, -1)) }) { Text(stringResource(R.string.move_up)) }
                            TextButton(enabled = index < rows.lastIndex, onClick = { vm.saveProviders(list.moveVisible(rows, index, 1)) }) { Text(stringResource(R.string.move_down)) }
                        }
                        TextButton(onClick = { vm.saveProviders(list.copy(concealed = list.concealed + id)) }) { Text(stringResource(R.string.flow_hide)) }
                    }
                }
            }
        }
        val hidden = (providers.map { it.text("id") } + list.order + list.concealed + keyed + groups.map { it.text("id") }).distinct().filter { it.isNotBlank() && it !in rows }
        if (hidden.isNotEmpty()) {
            Text(stringResource(R.string.flow_hidden))
            Panel { hidden.forEach { id ->
                PanelRow(stringResource(R.string.show_provider, providerLabel(id)), vendor = id) {
                    vm.saveProviders(list.add(id).copy(concealed = list.concealed - id))
                }
            } }
        }
        return
    }
    if (vendor != null) FlowTitle(project ?: providerLabel(vendor!!), back) {
        if (!usageOnly) IconButton(onClick = { usage = true }) { HomeIcon(R.drawable.ic_history, t(Text.Usage)) }
        if (selected == null && addable.any { it.text("id") == vendor }) IconButton(onClick = { add(vendor) }) {
            HomeIcon(R.drawable.ic_plus, stringResource(R.string.shell_add))
        }
    }
    if (vendor == "elevenlabs") Hint(stringResource(R.string.elevenlabs_speech))
    when {
        selected != null -> {
            val check = selected.obj("check")
            Panel {
                PanelRow(keyLabel(selected), selected.text("project"), vendor = selected.text("vendor")) { editor = "metadata" }
                if (selected.text("purpose").isNotBlank()) PanelRow(t(Text.Purpose), selected.text("purpose"))
                PanelRow(statusText(check.text("result")), check.text("checked_at").take(10), t(Text.CheckKey), warning = unverified(selected)) {
                    if (!busy) vm.mutate("POST", "/v1/me/keys/${selected.text("id")}/check", verify = verify) { reload++ }
                }
                PanelRow(t(Text.Status), statusText(selected.text("status")), t(Text.KeyVersion) + " " + selected.text("key_version"))
                PanelRow(t(Text.LastUsed), selected.text("last_used_via_keyala_at").ifBlank { "—" })
            }
            TextButton(onClick = { editor = "metadata" }) { Text(t(Text.Edit)) }
        }
        vendor != null -> {
            Panel {
                PanelRow(project ?: providerLabel(vendor!!), t(Text.Last30), summary?.let { metric.formatted(it.obj("totals"), locale) } ?: "—", vendor!!)
            }
            if (providerKeys.isEmpty()) Hint(t(Text.Empty))
            Panel {
                if (project == null) providerKeys.map { it.text("project") }.filter(String::isNotBlank).distinct().sorted().forEach { label ->
                    PanelRow(label, t(Text.Project)) { project = label }
                }
                providerKeys.filter { it.text("project") == project.orEmpty() }.forEach { stored ->
                    val id = stored.text("id")
                    PanelRow(keyLabel(stored), t(Text.Apps) + "  " + stored.text("grant_count"), value(id), warning = unverified(stored)) { keyId = id }
                }
            }
        }
        else -> {
            Segments(t(Text.WalletMoney), t(Text.WalletTokens), metric == WalletMetric.Usage) {
                vm.setWalletMetric(if (it) WalletMetric.Usage else WalletMetric.Money)
            }
            if (keys.isEmpty()) {
                EmptyHome(R.string.flow_empty, R.drawable.spot_key, { add() })
                TextButton(onClick = { usage = true }, modifier = Modifier.fillMaxWidth()) { Text(t(Text.Usage)) }
            }
            else {
                Surface(onClick = { usage = true }, modifier = Modifier.fillMaxWidth(), color = LocalAccent.current.deep,
                    contentColor = Color.White, shape = RoundedCornerShape(22.dp)) {
                    Row(Modifier.padding(20.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("${period.from} – ${period.to.minusDays(1)}", style = MaterialTheme.typography.labelLarge)
                            val total = summary?.let { metric.formatted(it.obj("totals"), locale) }
                            androidx.compose.animation.Crossfade(total ?: "—", animationSpec = androidx.compose.animation.core.tween(150), label = "metric") {
                                AmountText(it, MaterialTheme.typography.displaySmall)
                            }
                            if (metric == WalletMetric.Usage && total != null) Text(stringResource(R.string.flow_tokens))
                        }
                        HomeIcon(R.drawable.ic_next, t(Text.Usage))
                    }
                }
                Panel {
                    rows.forEach { id ->
                        val saved = keys.filter { it.text("vendor") == id }
                        PanelRow(providerLabel(id), t(Text.Keys) + "  " + saved.size, value(id), id, saved.any(::unverified)) { vendor = id }
                    }
                }
            }
        }
    }
    if (selected != null && groups.isNotEmpty()) {
        Text(t(Text.Apps), style = MaterialTheme.typography.titleMedium)
        Panel { groups.forEach { item ->
            PanelRow(item.text("label").ifBlank { item.text("id") }, amount = value(item.text("id")))
        } }
    }
    if (selected != null) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            FilledTonalButton(onClick = { rotate = true }, enabled = !busy, modifier = Modifier.weight(1f).heightIn(min = 48.dp)) { Text(t(Text.RotateSecret)) }
            FilledTonalButton(onClick = { remove = true }, enabled = !busy, modifier = Modifier.weight(1f).heightIn(min = 48.dp),
                colors = ButtonDefaults.filledTonalButtonColors(containerColor = MaterialTheme.colorScheme.errorContainer, contentColor = MaterialTheme.colorScheme.onErrorContainer)) { Text(t(Text.Delete)) }
        }
    }
    if (editor == "new") {
        ModalBottomSheet(onDismissRequest = { editor = null }, containerColor = MaterialTheme.colorScheme.surfaceVariant, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                val id = method
                if (id == null) {
                    Text(stringResource(R.string.shell_add), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                    val columns = if (LocalDensity.current.fontScale >= 1.4f) 2 else 3
                    addable.chunked(columns).forEach { chunk ->
                        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            chunk.forEach { provider ->
                                val code = provider.text("id")
                                Surface(onClick = { method = code }, modifier = Modifier.weight(1f).fillMaxHeight(), shape = RoundedCornerShape(18.dp)) {
                                    Column(Modifier.padding(8.dp).heightIn(min = 86.dp), verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
                                        horizontalAlignment = Alignment.CenterHorizontally) {
                                        ProviderLogo(code, 38.dp)
                                        Text(providerLabel(code), style = MaterialTheme.typography.labelMedium)
                                    }
                                }
                            }
                            repeat(columns - chunk.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                } else {
                    FlowTitle(providerLabel(id), { method = null })
                    if (id == "openrouter" && addable.any { it.text("id") == id && it.hasCapability("oauth") }) {
                        Button(onClick = { editor = null; vm.startOAuth(project, open) }, enabled = !busy, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
                            Text(stringResource(R.string.flow_oauth))
                        }
                    }
                    Panel { PanelRow(stringResource(R.string.flow_paste), vendor = id) { paste = true } }
                    Panel { PanelRow(stringResource(R.string.from_computer)) { computer = true } }
                }
            }
        }
    }
    oauth?.let { flow -> Receipt {
        Field(Text.Status, statusText(flow.text("status").ifBlank { "pending" }))
        if (flow.text("status") in listOf("", "pending")) TextButton(onClick = vm::cancelOAuth) { Text(t(Text.Cancel)) }
    } }
    val snapshots = connections.filter { connection -> keys.any { it.text("id") == connection.text("key_id") } }.filter {
        when (scope.type) {
            "vendor" -> it.text("vendor") == scope.id
            "key" -> it.text("key_id") == scope.id
            "project" -> providerKeys.any { saved -> saved.text("project") == scope.id && saved.text("id") == it.text("key_id") }
            else -> true
        }
    }
    if (vendor != null && snapshots.isNotEmpty()) {
        Headline(t(Text.ProviderSnapshots))
        Hint(t(Text.ProviderObservations))
        snapshots.forEach { ProviderSnapshot(it, providers) }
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
    val vendor = existing?.text("vendor") ?: preferredVendor ?: return
    var name by remember { mutableStateOf(existing?.text("name").orEmpty()) }
    var purpose by remember { mutableStateOf(existing?.text("purpose").orEmpty()) }
    var project by remember { mutableStateOf(existing?.text("project") ?: preferredProject.orEmpty()) }
    var secret by remember { mutableStateOf("") }
    Column(Modifier.imePadding(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        val focus = remember { FocusRequester() }
        Panel { PanelRow(providerTitle(vendor), vendor = vendor) }
        OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth().focusRequester(focus), label = { Text(t(Text.KeyName)) }, singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next))
        if (existing == null) {
            LaunchedEffect(Unit) { focus.requestFocus() }
            SecretField(secret, { secret = it })
            Hint(providers.find { it.text("id") == vendor }?.keyHint().orEmpty())
            if (vendor == "elevenlabs") Hint(stringResource(R.string.elevenlabs_speech))
        } else {
            WalletInput(project, { project = it }, Text.Project)
            WalletInput(purpose, { purpose = it }, Text.Purpose)
        }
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
