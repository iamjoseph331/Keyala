package io.keyala.android

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.serialization.json.*
import java.time.Instant

internal fun JsonObject.needsPersonalKey(keys: List<JsonObject>) =
    get("coupon") !is JsonObject && (obj("key").flag("removed") ||
        keys.none { it.text("id") == text("key_id") && it.text("vendor") == billingVendor() && it.text("status") == "active" })

@Composable private fun AppMark(name: String) {
    val palette = listOf(0xFF3665AA, 0xFF28775D, 0xFF864369, 0xFF895E26)
    Surface(shape = RoundedCornerShape(12.dp), color = Color(palette[name.hashCode().and(3)]), contentColor = Color.White) {
        Box(Modifier.sizeIn(minWidth = 40.dp, minHeight = 40.dp), contentAlignment = Alignment.Center) {
            Text(name.take(1).uppercase(), fontWeight = FontWeight.Bold)
        }
    }
}

internal fun activeAlertTarget(target: String, grants: List<JsonObject>): String? =
    target.takeIf { grants.any { it.text("id") == target && it.text("revoked_at").isBlank() } }

@Composable
internal fun GrantList(vm: KeyalaViewModel, verify: suspend () -> Boolean, scroll: ScrollState, onNested: (Boolean) -> Unit) {
    val grants by vm.grants.collectAsStateWithLifecycle()
    val keys by vm.keys.collectAsStateWithLifecycle()
    val history by vm.history.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val alert by vm.alertGrant.collectAsStateWithLifecycle()
    var selected by rememberSaveable { mutableStateOf<String?>(null) }
    var modal by remember { mutableStateOf("") }
    var activity by rememberSaveable { mutableStateOf(false) }
    var copied by remember { mutableStateOf(false) }
    var revision by remember { mutableIntStateOf(0) }
    val active = grants.filter { it.text("revoked_at").isBlank() }
    val grant = active.find { it.text("id") == selected }
    val context = LocalContext.current
    val now by produceState(Instant.now(), grant?.text("id")) {
        while (true) { value = Instant.now(); kotlinx.coroutines.delay(if (grant?.isAgent() == true) 1000 else 30_000) }
    }
    fun select(id: String?) {
        selected = id
        revision++
        activity = false
        modal = ""
        copied = false
    }
    LaunchedEffect(alert) {
        val target = alert ?: return@LaunchedEffect
        if (vm.alertGrant.compareAndSet(target, null)) {
            val id = activeAlertTarget(target, vm.grants.value)
            select(id)
            if (id == null) vm.error.value = "connection_ended"
        }
    }
    DisposableEffect(grant != null) {
        onNested(grant != null)
        onDispose { onNested(false) }
    }
    LaunchedEffect(selected, activity) { scroll.scrollTo(0) }
    if (grant == null) {
        if (active.isEmpty()) EmptyHome(R.string.shell_empty_apps, R.drawable.spot_apps)
        val (agents, apps) = active.partition { it.isAgent() }
        if (agents.isNotEmpty()) {
            Text(stringResource(R.string.hub_agents), style = MaterialTheme.typography.labelLarge)
            Panel { agents.forEach { item ->
                val open = { select(item.text("id")) }
                AgentGrantRow(item, now, open, open)
            } }
        }
        if (apps.isNotEmpty()) {
            Text(t(Text.Apps), style = MaterialTheme.typography.labelLarge)
            Panel { apps.forEach { item ->
                val name = item.obj("app").text("name")
                val coupon = item["coupon"] as? JsonObject
                val needs = item.needsPersonalKey(keys)
                Row(Modifier.fillMaxWidth().clickable { select(item.text("id")) }.padding(14.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    AppMark(name)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(name, style = MaterialTheme.typography.titleMedium)
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            if (coupon != null) HomeIcon(R.drawable.ic_ticket) else ProviderLogo(item.billingVendor(), 18.dp)
                            Text(if (coupon != null) stringResource(R.string.flow_coupon) else providerTitle(item.billingVendor()),
                                style = MaterialTheme.typography.bodySmall)
                        }
                    }
                    Column(Modifier.widthIn(max = 120.dp), horizontalAlignment = Alignment.End) {
                        if (needs) RequestChip(stringResource(R.string.hub_missing), false, true)
                        else {
                            AmountText(money(if (coupon != null) coupon["remaining_usd"] else item["spent_usd"]))
                            Text(if (coupon != null) stringResource(R.string.hub_left) else policyDescription(item.obj("policy")),
                                style = MaterialTheme.typography.labelSmall)
                        }
                    }
                }
            } }
        }
        return
    }
    val id = grant.text("id")
    val agent = grant.isAgent()
    val coupon = grant["coupon"] as? JsonObject
    val current = revision
    val back: () -> Unit = { if (activity) activity = false else select(null) }
    DepthMotion(id + activity, back)
    FlowTitle(if (activity) stringResource(R.string.shell_activity) else t(Text.Apps), back)
    if (activity) {
        RecentActivity(history.filter { it.text("grant_id") == id }, vm::showRequest, if (vm.hasMoreHistory.collectAsStateWithLifecycle().value) vm::moreHistory else null)
        return
    }
    if (agent) AgentIdentityHeader(grant) else {
        val name = grant.obj("app").text("name")
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            AppMark(name)
            Text(name, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
        }
    }
    val ended = agent && !agentGrantActive(grant, now)
    if (agent) {
        val hours = grant.agentEndHours(now) ?: 0
        val label = when {
            ended -> stringResource(R.string.agent_ended_short)
            hours > 0 -> stringResource(R.string.agent_ends_hours, hours)
            else -> stringResource(R.string.agent_ends_minutes, grant.agentEndMinutes(now) ?: 0)
        }
        Surface(color = Color(0xFFFFE9C9), contentColor = Color(0xFF834100), shape = RoundedCornerShape(14.dp)) {
            Text(label, Modifier.fillMaxWidth().padding(16.dp), fontWeight = FontWeight.Bold)
        }
    }
    AmountText(money(grant["spent_usd"]), MaterialTheme.typography.displaySmall)
    grant.text("request_count").takeIf(String::isNotBlank)?.let { Field(Text.Requests, it) }
    BlockedSummary(grant)
    if (coupon != null) CouponCreditCard(coupon, compact = true)
    Panel {
        if (coupon == null) {
            val label = if (grant.needsPersonalKey(keys)) stringResource(R.string.hub_missing) else keyLabel(grant.obj("key"))
            if (agent) Column(Modifier.padding(horizontal = 16.dp)) { AgentKeyValue(stringResource(R.string.agent_key), label, lock = true) }
            else PanelRow(label, t(Text.ChangeKey), vendor = grant.billingVendor()) { modal = "key" }
        }
        if (agent) agentPairCommand(grant.text("vendor"))?.let { command ->
            PanelRow(stringResource(R.string.agent_pair_again), if (copied) stringResource(R.string.agent_command_copied) else command) {
                context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Keyala", command))
                copied = true
            }
        }
        PanelRow(stringResource(R.string.agent_access), policyDescription(grant.obj("policy")),
            click = if (ended || coupon != null) null else ({ modal = "policy" }))
        PanelRow(stringResource(R.string.shell_activity)) { activity = true }
    }
    OutlinedButton(onClick = { modal = "revoke" }, enabled = !busy, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp)) {
        Text(stringResource(if (agent && !ended) R.string.hub_end else R.string.agent_disconnect), color = MaterialTheme.colorScheme.error)
    }
    val close = { modal = "" }
    when (modal) {
        "key" -> if (!agent && coupon == null) KeyPicker(keys, grant.billingVendor(), grant.text("key_id"), close) { key ->
            vm.mutate("PUT", "/v1/me/grants/$id/key", json("key_id" to key), verify) { close() }
        }
        "policy" -> if (agent) AgentAccessSheet(initial = grant.obj("policy"), isRequest = false, futureCallsLabel = true,
            busy = busy, expiresAt = grant.obj("policy").text("expires_at"), onDismiss = close,
            onConfirm = { policy -> if (policy != null) vm.updateAgentPolicy(id, policy, verify,
                stillSelected = { selected == id && revision == current && modal == "policy" }, done = close) })
        else if (coupon == null) PolicyDialog(Text.Edit, true, false, close) { policy ->
            vm.mutate("PATCH", "/v1/me/grants/$id", buildJsonObject { put("policy", policy!!) }, verify)
            close()
        }
        "revoke" -> ConfirmDialog(Text.Revoke, Text.RevokeHint, close) {
            close()
            vm.mutate("DELETE", "/v1/me/grants/$id") { select(null) }
        }
    }
}

@Composable internal fun RecentActivity(rows: List<JsonObject>, open: (String) -> Unit, more: (() -> Unit)?) {
    Text(stringResource(R.string.hub_activity), style = MaterialTheme.typography.titleMedium)
    if (rows.isEmpty()) Hint(t(Text.Empty))
    Panel { rows.forEach { row ->
        PanelRow(row.text("model"), (row.activityTime()?.let { "${it.toLocalDate()} ${it.toLocalTime()}" } ?: "—") + "  " + statusText(row.text("status")),
            row.actualAmount() ?: "—", row.text("vendor")) { open(row.text("id")) }
    } }
    if (more != null) TextButton(onClick = more) { Text(t(Text.More)) }
}

@Composable
internal fun ConnectPage(vm: KeyalaViewModel, link: ReviewLink, preview: JsonObject, revision: Int,
                         verify: suspend () -> Boolean, onAddKey: () -> Unit) {
    val ready by vm.connected.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val all by vm.keys.collectAsStateWithLifecycle()
    val agent = preview.isAgent()
    val vendor = preview.text("vendor")
    val alternatives = preview.alternativeKeys()
    val coupon = preview["coupon"] as? JsonObject
    var personal by rememberSaveable(revision) { mutableStateOf(false) }
    val sponsored = coupon != null && !personal
    val billing = when {
        agent -> vendor
        personal -> preview.text("key_billing_vendor").ifBlank { preview.billingVendor() }
        else -> preview.billingVendor()
    }
    val keys = when {
        sponsored -> emptyList()
        personal -> alternatives
        else -> eligibleKeys(all, billing).filter { it.text("status") == "active" }
    }
    var chosen by rememberSaveable(revision, personal) { mutableStateOf<String?>(null) }
    var picker by remember { mutableStateOf(false) }
    val selected = if (chosen == null) keys.singleOrNull() else keys.find { it.text("id") == chosen }
    val enabled = ready && !busy && preview.text("kind") in listOf("app", "agent") &&
        (if (sponsored) !agent && coupon!!.text("batch_id").isNotEmpty() else selected != null)
    Dialog(onDismissRequest = vm::closeLink, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding()) {
                Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).heightIn(min = maxHeight).padding(18.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    FlowTitle(stringResource(R.string.agent_connect_title), vm::closeLink)
                    if (agent) AgentIdentityHeader(preview) else {
                        val name = preview.obj("app").text("name")
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            AppMark(name)
                            Column {
                                Text(name, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                                Hint(preview.text("origin").ifBlank { t(Text.Unverified) })
                            }
                        }
                    }
                    Text(if (agent) stringResource(R.string.agent_key) else stringResource(R.string.hub_pay), style = MaterialTheme.typography.labelLarge)
                    if (coupon != null) {
                        val balance = coupon.obj("coupon")["remaining_usd"] ?: coupon["per_coupon_usd"]
                        Surface(color = if (sponsored) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surface,
                            shape = RoundedCornerShape(18.dp)) {
                            Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                                Choice(stringResource(R.string.flow_coupon) + "  " + money(balance), sponsored) { personal = false }
                                if (sponsored) Text(stringResource(R.string.coupon_only_in, preview.obj("app").text("name")), style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                        if (alternatives.isNotEmpty()) Panel {
                            Box(Modifier.padding(horizontal = 16.dp)) { Choice(stringResource(R.string.hub_mykey), personal) { personal = true } }
                        }
                    }
                    if (!sponsored) Panel {
                        PanelRow(providerTitle(billing), selected?.let(::keyLabel) ?: stringResource(
                            if (keys.isEmpty()) R.string.shell_add else R.string.agent_choose_key), vendor = billing) {
                            if (keys.isEmpty()) onAddKey() else picker = true
                        }
                    }
                    if (vendor != billing || agent) Field(Text.Vendor, providerTitle(vendor))
                    Panel {
                        Column(Modifier.padding(horizontal = 16.dp)) {
                            AgentKeyValue(stringResource(R.string.agent_access), t(Text.Ask), lock = true)
                            if (agent) AgentKeyValue(stringResource(R.string.agent_ends_label), stringResource(R.string.agent_in_24_hours))
                        }
                    }
                    Hint(vm.server.collectAsStateWithLifecycle().value)
                    if (sponsored) Hint(stringResource(R.string.hub_never))
                    Spacer(Modifier.weight(1f))
                    Button(onClick = { vm.decideLink(link, revision, "approve", policy("ask", ""), verify, billing, selected?.text("id")) },
                        enabled = enabled, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp)) { Text(stringResource(R.string.agent_connect_action)) }
                    OutlinedButton(onClick = { vm.decideLink(link, revision, "deny", policy("ask", ""), verify) },
                        enabled = ready && !busy, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text(t(Text.Deny)) }
                }
            }
        }
    }
    if (picker) KeyPicker(keys, billing, chosen.orEmpty(), { picker = false }) { chosen = it; picker = false }
}
