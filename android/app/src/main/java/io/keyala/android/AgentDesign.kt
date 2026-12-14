package io.keyala.android

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import kotlinx.coroutines.delay
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import java.time.Instant

internal const val CONNECTED_TOAST_MILLIS = 2_500L

internal fun JsonObject.agentRequestHasPayload(): Boolean = this["payload"]?.let { it != JsonNull } == true && !flag("purged")
internal fun actualOrEstimatedCost(actual: kotlinx.serialization.json.JsonElement?, estimate: kotlinx.serialization.json.JsonElement?) = actual?.takeIf { it != JsonNull } ?: estimate

internal object AgentColors {
    val navyDark = Color(0xFF171613)
    val navyLight = Color(0xFFFAF7F2)
    val panelDark = Color(0xFF24221F)
    val panelLight = Color.White
    val tealDark = Color(0xFF8CC29E)
    val tealLight = Color(0xFF3D7A57)
    val creamDark = Color(0xFFFAF7F2)
    val creamLight = Color(0xFF1F1B16)
    val mutedDark = Color(0xFFB3ABA0)
    val mutedLight = Color(0xFF7A7268)
    val lineDark = Color(0xFF3D3933)
    val lineLight = Color(0xFFECE6DC)
    val codeDark = Color(0xFF12110E)
    val codeLight = Color(0xFFEFEAE1)
    val warningDark = Color(0xFFFFB866)
    val warningLight = Color(0xFF914D17)
    val buttonTextDark = Color(0xFF151C17)
}

@Composable
internal fun AgentConnectEntry(initialCode: String, server: String, onDismiss: () -> Unit, onReview: (String) -> Unit) {
    val focus = remember { androidx.compose.ui.focus.FocusRequester() }
    var field by remember(initialCode) {
        mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(initialCode, androidx.compose.ui.text.TextRange(initialCode.length)))
    }
    val normalized = pairingCode(field.text) ?: couponCode(field.text, server)
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxWidth().padding(horizontal = 20.dp).widthIn(max = 520.dp), shape = RoundedCornerShape(24.dp), color = MaterialTheme.colorScheme.surface) {
            Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    TextButton(onClick = onDismiss, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.cancel)) }
                    Text(stringResource(R.string.agent_connect_title), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                }
                OutlinedTextField(
                    value = field,
                    onValueChange = {
                        val edited = editedPairingCode(it.text, server)
                        field = if (edited == it.text) it else androidx.compose.ui.text.input.TextFieldValue(edited, androidx.compose.ui.text.TextRange(edited.length))
                    },
                    modifier = Modifier.fillMaxWidth().focusRequester(focus),
                    label = { Text(stringResource(R.string.agent_connection_code)) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii, capitalization = androidx.compose.ui.text.input.KeyboardCapitalization.Characters),
                )
                LaunchedEffect(initialCode) { if (initialCode == "KY-") focus.requestFocus() }
                Button(onClick = { normalized?.let(onReview) }, enabled = normalized != null, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                    Text(stringResource(R.string.agent_review))
                }
            }
        }
    }
}

@Composable
internal fun AgentConnectReviewDialog(
    preview: JsonObject,
    selectedKey: JsonObject?,
    keyCount: Int,
    busy: Boolean,
    ready: Boolean,
    onChooseKey: () -> Unit,
    onAddKey: () -> Unit,
    onConnect: () -> Unit,
    onDeny: () -> Unit,
    onDismiss: () -> Unit,
) {
    val app = preview.obj("app")
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxWidth().fillMaxHeight(0.94f).padding(12.dp), shape = RoundedCornerShape(20.dp), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    TextButton(onClick = onDismiss, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.cancel)) }
                    Text(stringResource(R.string.agent_review_connection), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    AgentIdentityHeader(preview)
                    Column(Modifier.fillMaxWidth().padding(horizontal = 2.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        AgentKeyValue(stringResource(R.string.agent_data_goes_to), providerTitle(preview.text("vendor")))
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        val selectedLabel = selectedKey?.let(::keyLabel).orEmpty()
                        val keyDescription = stringResource(R.string.agent_key) + ": " + (selectedLabel.ifBlank { stringResource(R.string.agent_choose_key) })
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(role = Role.Button, onClick = if (keyCount > 0) onChooseKey else onAddKey)
                                .semantics(mergeDescendants = true) { contentDescription = keyDescription },
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(stringResource(R.string.agent_key), color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Text(selectedLabel.ifBlank { stringResource(if (keyCount > 0) R.string.agent_choose_key else R.string.agent_no_matching_key) }, color = MaterialTheme.colorScheme.primary)
                        }
                        if (keyCount == 0) TextButton(onClick = onAddKey, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                            Text(stringResource(R.string.agent_add_key_first, providerTitle(preview.text("vendor"))))
                        }
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        AgentKeyValue(stringResource(R.string.agent_each_call), stringResource(R.string.agent_asks_first))
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        AgentKeyValue(stringResource(R.string.agent_ends_label), stringResource(R.string.agent_in_24_hours))
                    }
                }
                Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = onConnect, enabled = ready && !busy && selectedKey != null, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text(stringResource(R.string.agent_connect_action)) }
                    OutlinedButton(onClick = onDeny, enabled = ready && !busy, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text(stringResource(R.string.agent_deny_action)) }
                }
            }
        }
    }
}

@Composable
internal fun AgentTerminalTile(modifier: Modifier = Modifier, label: String = stringResource(R.string.agent_badge)) {
    Surface(
        modifier = modifier.semantics(mergeDescendants = true) { contentDescription = label },
        shape = RoundedCornerShape(12.dp),
        color = if (androidx.compose.foundation.isSystemInDarkTheme()) Color(0xFF2E4336) else Color(0xFFE2EEE4),
        contentColor = if (androidx.compose.foundation.isSystemInDarkTheme()) AgentColors.tealDark else AgentColors.tealLight,
    ) {
        Box(Modifier.size(46.dp), contentAlignment = Alignment.Center) {
            Text("›_", fontFamily = FontFamily.Monospace, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        }
    }
}

@Composable
internal fun AgentBadge() {
    Surface(shape = RoundedCornerShape(5.dp), color = if (androidx.compose.foundation.isSystemInDarkTheme()) Color(0xFF263A2E) else Color(0xFFE2EEE4)) {
        Text(stringResource(R.string.agent_badge), Modifier.padding(horizontal = 6.dp, vertical = 3.dp), style = MaterialTheme.typography.labelSmall, color = if (androidx.compose.foundation.isSystemInDarkTheme()) AgentColors.tealDark else AgentColors.tealLight)
    }
}

@Composable
internal fun AgentSelfReported() {
    Surface(shape = RoundedCornerShape(4.dp), color = MaterialTheme.colorScheme.surfaceVariant) {
        Text(stringResource(R.string.agent_self_reported_short), Modifier.padding(horizontal = 6.dp, vertical = 2.dp), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
internal fun AgentAccessSheet(
    initial: JsonObject,
    isRequest: Boolean,
    futureCallsLabel: Boolean = false,
    busy: Boolean = false,
    expiresAt: String? = null,
    title: String = stringResource(R.string.agent_access_title),
    submitLabel: String = stringResource(if (isRequest) R.string.agent_use_access else R.string.agent_apply_access),
    minimumBudget: String = "0",
    onDismiss: () -> Unit,
    onConfirm: (JsonObject?) -> Unit,
) {
    val originalMode = initial.text("mode").let { if (it == "ask") "once" else it }
    var mode by remember(initial, isRequest) { mutableStateOf(originalMode.takeIf { it in listOf("once", "count", "budget") } ?: "once") }
    val minimumCount = if (isRequest) 1 else 0
    var count by remember(initial, isRequest) { mutableIntStateOf(initial.text("remaining_count").toIntOrNull()?.coerceIn(minimumCount, 1_000_000) ?: if (isRequest) 5 else 0) }
    var budget by remember(initial) { mutableStateOf(initial.text("remaining_usd").ifBlank { "1.00" }) }
    var now by remember { mutableStateOf(Instant.now()) }
    val decreaseLabel = stringResource(R.string.agent_count_decrease)
    val increaseLabel = stringResource(R.string.agent_count_increase)
    LaunchedEffect(expiresAt) { while (true) { now = Instant.now(); delay(1_000) } }
    val expired = expiresAt?.let { runCatching { !Instant.parse(it).isAfter(now) }.getOrDefault(true) } ?: false
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
            Surface(
                modifier = Modifier.fillMaxWidth().widthIn(max = 560.dp).heightIn(max = (LocalConfiguration.current.screenHeightDp * 0.90f).dp),
                shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
                color = MaterialTheme.colorScheme.surface,
                tonalElevation = 8.dp,
            ) {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        TextButton(onClick = onDismiss, modifier = Modifier.padding(start = 8.dp).heightIn(min = 48.dp)) { Text(stringResource(R.string.cancel)) }
                        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                    }
                    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        AgentModeRow("once", stringResource(R.string.agent_policy_once), mode, enabled = !expired && !busy) { mode = it }
                        AgentModeRow("count", stringResource(R.string.agent_policy_next_calls), mode, if (isRequest) stringResource(R.string.agent_includes_this_call) else null, enabled = !expired && !busy) { mode = it }
                        if (mode == "count") Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                            Text(stringResource(R.string.agent_next_calls_value, count), style = MaterialTheme.typography.titleMedium)
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                TextButton(onClick = { count = (count - 1).coerceAtLeast(minimumCount) }, modifier = Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp).semantics { contentDescription = decreaseLabel }, enabled = count > minimumCount && !expired && !busy) { Text("−") }
                                TextButton(onClick = { count = (count + 1).coerceAtMost(1_000_000) }, modifier = Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp).semantics { contentDescription = increaseLabel }, enabled = count < 1_000_000 && !expired && !busy) { Text("+") }
                            }
                        }
                        AgentModeRow("budget", stringResource(R.string.agent_policy_budget), mode, if (isRequest) stringResource(R.string.agent_includes_this_call) else null, enabled = !expired && !busy) { mode = it }
                        if (mode == "budget") Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                            OutlinedTextField(budget, { budget = it }, modifier = Modifier.widthIn(min = 100.dp, max = 160.dp), singleLine = true, enabled = !expired && !busy, label = { Text(stringResource(if (futureCallsLabel) R.string.agent_future_calls else R.string.agent_amount_label)) }, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal), prefix = { Text("$") })
                        }
                    }
                    if (expired) Text(stringResource(R.string.agent_access_expired), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
                    Button(
                        onClick = {
                            val stillActive = expiresAt?.let { runCatching { Instant.parse(it).isAfter(Instant.now()) }.getOrDefault(false) } ?: true
                            if (stillActive) {
                                val value = runCatching { agentPolicyRequest(mode, if (mode == "count") count.toString() else budget, isRequest, minimumBudget) }.getOrNull()
                                if (value != null || mode == "once") onConfirm(value)
                            }
                        },
                        enabled = !expired && !busy && runCatching { agentPolicyRequest(mode, if (mode == "count") count.toString() else budget, isRequest, minimumBudget) }.isSuccess,
                        modifier = Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 20.dp).heightIn(min = 48.dp),
                    ) { Text(submitLabel) }
                }
            }
        }
    }
}

@Composable
private fun AgentModeRow(value: String, title: String, selected: String, subtitle: String? = null, enabled: Boolean = true, onSelect: (String) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).selectable(selected = selected == value, enabled = enabled, role = Role.RadioButton, onClick = { onSelect(value) }),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected == value, onClick = null)
        Column(Modifier.padding(start = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            subtitle?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
    }
}

internal fun agentGrantActive(grant: JsonObject, now: Instant): Boolean = grant.isAgent() && grant.text("revoked_at").isBlank() &&
    (grant.agentEndMinutes(now)?.let { it > 0 } ?: false)

internal val agentAccessModes = listOf("once", "count", "budget")

internal fun agentPolicyRequest(mode: String, amount: String, isRequest: Boolean, minimumBudget: String = "0"): JsonObject? = when (mode) {
    "once" -> if (isRequest) null else policy("ask", "")
    "count" -> if (isRequest) policy("count", amount) else agentCountPolicy(amount)
    "budget" -> agentBudgetPolicy(amount, if (isRequest) minimumBudget else "0")
    else -> error("invalid_agent_policy")
}

private fun agentCountPolicy(amount: String): JsonObject {
    val count = amount.toBigDecimalOrNull() ?: error("invalid_amount")
    require(count >= java.math.BigDecimal.ZERO && count <= java.math.BigDecimal("1000000") && count.stripTrailingZeros().scale() <= 0) { "invalid_amount" }
    return buildJsonObject { put("mode", "count"); put("remaining_count", count.intValueExact()) }
}

private fun agentBudgetPolicy(amount: String, minimum: String): JsonObject {
    val budget = amount.toBigDecimalOrNull() ?: error("invalid_amount")
    val floor = minimum.toBigDecimalOrNull() ?: error("invalid_amount")
    require(budget >= floor && budget >= java.math.BigDecimal.ZERO && budget <= java.math.BigDecimal("10000")) { "invalid_amount" }
    return buildJsonObject { put("mode", "budget"); put("remaining_usd", kotlinx.serialization.json.JsonPrimitive(budget)) }
}

internal suspend fun revalidateAgentGrantAfterAuth(
    id: String,
    verify: suspend () -> Boolean,
    stillSelected: () -> Boolean,
    loadLatest: suspend () -> JsonObject?,
    now: () -> Instant = Instant::now,
): JsonObject? {
    if (!verify()) return null
    currentCoroutineContext().ensureActive()
    if (!stillSelected()) return null
    val latest = loadLatest() ?: return null
    currentCoroutineContext().ensureActive()
    if (!stillSelected() || latest.text("id") != id || !agentGrantActive(latest, now())) return null
    return latest
}

internal fun agentPairCommand(vendor: String): String? = vendor.takeIf { it in setOf("openai", "openrouter", "gemini", "xai") }?.let { "keyala-agent pair --vendor $it" }

internal fun requestCharacterCount(value: kotlinx.serialization.json.JsonElement?): Int {
    val raw = value?.let { wireJson.encodeToString(kotlinx.serialization.json.JsonElement.serializer(), it) }.orEmpty()
    return raw.codePointCount(0, raw.length)
}

@Composable
internal fun AgentProviderMark(vendor: String, size: androidx.compose.ui.unit.Dp = 22.dp) {
    val mark = when (vendor.lowercase()) {
        "gemini" -> "✦"
        "openrouter" -> "↗"
        "anthropic" -> "A"
        "xai" -> "X"
        "openai" -> "O"
        else -> providerTitle(vendor).take(1).uppercase().ifBlank { "?" }
    }
    Surface(shape = androidx.compose.foundation.shape.CircleShape, color = MaterialTheme.colorScheme.secondaryContainer, contentColor = MaterialTheme.colorScheme.onSecondaryContainer) {
        Box(Modifier.size(size).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
            Text(mark, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.Bold)
        }
    }
}

@Composable
private fun AgentAccessValueRow(label: String, value: String, enabled: Boolean, onClick: () -> Unit) {
    val description = stringResource(R.string.agent_access_scope_description, label, value)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick).semantics(mergeDescendants = true) { contentDescription = description },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(label, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(value, style = MaterialTheme.typography.bodyMedium)
            Text("›", color = MaterialTheme.colorScheme.primary)
        }
    }
}

@Composable
internal fun AgentGrantRow(grant: JsonObject, now: Instant, onClick: () -> Unit, onPairAgain: () -> Unit) {
    val minutes = grant.agentEndMinutes(now) ?: 0
    val expired = minutes <= 0
    val hours = grant.agentEndHours(now) ?: 0
    val ending = if (expired) stringResource(R.string.agent_ended_short) else if (hours > 0) stringResource(R.string.agent_ends_hours, hours) else stringResource(R.string.agent_ends_minutes, minutes)
    Card(Modifier.fillMaxWidth(), shape = RoundedCornerShape(16.dp), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Row(Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).padding(14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            AgentTerminalTile(label = stringResource(R.string.agent_badge))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(grant.text("client_label").ifBlank { stringResource(R.string.agent_badge) }, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    AgentProviderMark(grant.text("vendor"), 18.dp)
                    Text("${providerTitle(grant.text("vendor"))}   ◷   $ending", color = if (expired) warningColor() else MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                }
            }
            Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(money(grant["spent_usd"]), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Medium)
                val mode = grant.obj("policy").text("mode")
                val accessDescription = stringResource(R.string.agent_access) + ": " + agentPolicySummary(grant)
                Text(if (mode == "ask") "◉" else if (mode == "count") "#" else "▣", Modifier.semantics { contentDescription = accessDescription }, color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (expired) TextButton(onClick = onPairAgain, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.agent_pair_again), color = warningColor()) }
            }
        }
    }
}

@Composable
internal fun AgentRequestRow(request: JsonObject, onClick: () -> Unit) {
    val status = request.text("status")
    val cost = if (status == "uncertain") request["estimated_usd"] else actualOrEstimatedCost(request["actual_usd"], request["estimated_usd"])
    val amount = if (status == "uncertain") stringResource(R.string.agent_uncertain_cost, money(cost)) else money(cost)
    val statusText = stringResource(agentTerminalStatus(status))
    Card(Modifier.fillMaxWidth(), shape = RoundedCornerShape(16.dp), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Column(Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                AgentTerminalTile(label = stringResource(R.string.agent_badge))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(request.text("client_label").ifBlank { stringResource(R.string.agent_badge) }, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    AgentBadge()
                    Text("✦  ${request.text("model")}", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(amount, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    Text(statusText, style = MaterialTheme.typography.labelMedium, color = if (status == "uncertain") warningColor() else MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            if (status == "uncertain") Text(stringResource(R.string.agent_uncertain_copy), style = MaterialTheme.typography.bodySmall, color = warningColor())
        }
    }
}

@Composable
internal fun AgentGrantDetailDialog(
    grant: JsonObject,
    now: Instant,
    busy: Boolean,
    copied: Boolean,
    onDismiss: () -> Unit,
    onAccess: () -> Unit,
    onDisconnect: () -> Unit,
    onRemove: () -> Unit,
    onCopyCommand: () -> Unit,
) {
    val minutes = grant.agentEndMinutes(now)
    val ended = minutes == null || minutes <= 0
    val hours = grant.agentEndHours(now) ?: 0
    val endText = when {
        minutes == null -> stringResource(R.string.agent_ended_short)
        ended -> stringResource(R.string.agent_ended_short)
        hours >= 1 -> stringResource(R.string.agent_ends_hours, hours)
        else -> stringResource(R.string.agent_ends_minutes, minutes)
    }
    val key = grant.obj("key")
    val command = agentPairCommand(grant.text("vendor"))
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxWidth().fillMaxHeight(0.94f).padding(12.dp), shape = RoundedCornerShape(20.dp), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(grant.text("client_label").ifBlank { stringResource(R.string.agent_badge) }, Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                    TextButton(onClick = onDismiss, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.close)) }
                }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        AgentTerminalTile(Modifier.size(56.dp))
                        AgentBadge()
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(grant.text("client_label").ifBlank { stringResource(R.string.agent_badge) }, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                            AgentSelfReported()
                        }
                        Text("◷  $endText", color = if (ended) warningColor() else MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    }
                    BlockedSummary(grant)
                    Card(Modifier.fillMaxWidth(), shape = RoundedCornerShape(16.dp), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
                        Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Row(Modifier.fillMaxWidth().heightIn(min = 52.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                                Text(stringResource(R.string.agent_provider), color = MaterialTheme.colorScheme.onSurfaceVariant)
                                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    AgentProviderMark(grant.text("vendor"))
                                    Text(providerTitle(grant.text("vendor")))
                                }
                            }
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            AgentKeyValue(stringResource(R.string.agent_key), key.takeIf { it.isNotEmpty() }?.let(::keyLabel) ?: "—", lock = true)
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            if (ended) AgentKeyValue(stringResource(R.string.agent_access), "—")
                            else AgentAccessValueRow(stringResource(R.string.agent_access), agentPolicySummary(grant), enabled = !busy, onClick = onAccess)
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            AgentKeyValue(stringResource(R.string.agent_spent), money(grant["spent_usd"]))
                        }
                    }
                    if (ended) Card(Modifier.fillMaxWidth(), shape = RoundedCornerShape(16.dp), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Text(stringResource(R.string.agent_pair_again), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                            if (command != null) {
                                Surface(shape = RoundedCornerShape(8.dp), color = if (androidx.compose.foundation.isSystemInDarkTheme()) AgentColors.codeDark else AgentColors.codeLight) {
                                    SelectionContainer { Text(command, Modifier.fillMaxWidth().padding(12.dp), fontFamily = FontFamily.Monospace, color = if (androidx.compose.foundation.isSystemInDarkTheme()) AgentColors.tealDark else AgentColors.tealLight) }
                                }
                                OutlinedButton(onClick = onCopyCommand, enabled = !busy, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                                    Text(stringResource(if (copied) R.string.agent_command_copied else R.string.agent_copy_command))
                                }
                            }
                        }
                    }
                }
                Button(
                    onClick = if (ended) onRemove else onDisconnect,
                    enabled = !busy,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp).heightIn(min = 48.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.surfaceVariant, contentColor = MaterialTheme.colorScheme.error),
                ) { Text(stringResource(if (ended) R.string.agent_remove_from_list else R.string.agent_disconnect)) }
            }
        }
    }
}

@Composable
private fun warningColor() = if (androidx.compose.foundation.isSystemInDarkTheme()) AgentColors.warningDark else AgentColors.warningLight

@Composable
internal fun AgentIdentityHeader(value: JsonObject) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}) {
        AgentTerminalTile(Modifier.size(56.dp))
        AgentBadge()
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(value.text("client_label").ifBlank { stringResource(R.string.agent_badge) }, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
            AgentSelfReported()
        }
    }
}

@Composable
internal fun AgentKeyValue(label: String, value: String, lock: Boolean = false) {
    val lockDescription = if (lock) stringResource(R.string.agent_key_locked) else ""
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = if (lock) Modifier.semantics(mergeDescendants = true) { contentDescription = lockDescription } else Modifier) {
            Text(value, style = MaterialTheme.typography.bodyMedium)
            if (lock) AgentLockIcon()
        }
    }
}

@Composable
private fun AgentLockIcon() {
    val color = MaterialTheme.colorScheme.onSurfaceVariant
    val fill = MaterialTheme.colorScheme.surface
    androidx.compose.foundation.Canvas(Modifier.size(18.dp).clearAndSetSemantics { }) {
        val sw = size.minDimension * .1f
        drawArc(color, 180f, 180f, false, Offset(size.width * .25f, size.height * .08f), Size(size.width * .5f, size.height * .58f), style = Stroke(sw))
        drawRoundRect(color, Offset(size.width * .12f, size.height * .42f), Size(size.width * .76f, size.height * .52f), CornerRadius(size.width * .08f))
        drawCircle(fill, size.minDimension * .07f, Offset(size.width * .5f, size.height * .66f))
        drawLine(fill, Offset(size.width * .5f, size.height * .68f), Offset(size.width * .5f, size.height * .79f), sw)
    }
}

internal fun agentTerminalStatus(status: String): Int = when (status) {
    "completed" -> R.string.agent_done
    "denied" -> R.string.agent_denied
    "expired" -> R.string.agent_expired
    "failed" -> R.string.agent_failed
    "uncertain" -> R.string.agent_uncertain
    "approved", "sending" -> R.string.agent_in_progress
    else -> R.string.agent_pending
}

@Composable
internal fun agentPolicySummary(grant: JsonObject): String = when (grant.obj("policy").text("mode")) {
    "count" -> stringResource(R.string.agent_next_calls_value, grant.obj("policy").text("remaining_count").toIntOrNull() ?: 0)
    "budget" -> money(grant.obj("policy")["remaining_usd"])
    else -> stringResource(R.string.agent_asks_first)
}
