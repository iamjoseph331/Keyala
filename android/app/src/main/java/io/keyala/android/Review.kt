package io.keyala.android

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.semantics.Role
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.*

internal fun JsonObject.reviewModes(): List<String> = when {
    text("grant_kind") !in listOf("app", "agent") -> emptyList()
    get("coupon") is JsonObject -> listOf("once")
    get("coupon") != null && get("coupon") != JsonNull -> emptyList()
    isAgentRequest() -> agentAccessModes
    else -> agentAccessModes + "trust"
}

internal fun allowLabel(mode: String) = when (mode) {
    "once" -> R.string.flow_allow
    "count" -> R.string.flow_calls
    "budget" -> R.string.flow_limit
    "trust" -> R.string.flow_trusted
    else -> error("invalid mode")
}

internal fun requestPreview(payload: JsonElement?): String {
    val body = payload as? JsonObject
    val messages = body?.get("messages") as? JsonArray
    val message = messages?.filterIsInstance<JsonObject>()?.lastOrNull { it.text("role") == "user" }
    return listOf(message?.text("content"), body?.text("prompt"), body?.text("input"), body?.text("text"))
        .firstOrNull { !it.isNullOrBlank() } ?: payload.toString()
}

internal class ReviewDraft {
    var selected by mutableStateOf("once")
    var count by mutableIntStateOf(5)
    var budget by mutableStateOf("")
    var alert by mutableStateOf("")
    var expanded by mutableStateOf(false)
}

@Composable
internal fun rememberReviewDraft() = rememberSaveable(saver = androidx.compose.runtime.saveable.listSaver<ReviewDraft, Any>(
    save = { listOf(it.selected, it.count, it.budget, it.alert, it.expanded) },
    restore = { values -> ReviewDraft().apply {
        selected = values[0] as String
        count = values[1] as Int
        budget = values[2] as String
        alert = values[3] as String
        expanded = values[4] as Boolean
    } }
)) { ReviewDraft() }

@Composable
internal fun ReviewControls(modes: List<String>, request: JsonObject, ready: Boolean, eligible: Boolean,
                            draft: ReviewDraft, decide: (Boolean, JsonObject?) -> Unit) = with(draft) {
    val mode = selected.takeIf { it in modes } ?: "once"
    val large = LocalDensity.current.fontScale >= 1.4f
    if (modes.size == 1) Text(stringResource(R.string.flow_once))
    if (modes.size > 1) {
        val labels = modes.map {
            stringResource(when (it) {
                "once" -> R.string.agent_policy_once
                "count" -> R.string.flow_next
                "budget" -> R.string.agent_policy_budget
                else -> R.string.flow_trust
            })
        }
        if (large) labels.forEachIndexed { i, label -> Choice(label, modes[i] == mode) { selected = modes[i] } }
        else Row(Modifier.fillMaxWidth().selectableGroup().height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            labels.forEachIndexed { i, label ->
                val active = modes[i] == mode
                val radius by animateFloatAsState(if (active) 24f else 6f, spring(stiffness = 750f), label = "scope shape")
                val fill by animateColorAsState(if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant, label = "scope color")
                val start = if (i == 0) 24.dp else radius.dp
                val end = if (i == labels.lastIndex) 24.dp else radius.dp
                Surface(Modifier.weight(if (active) 1.12f else 1f).fillMaxHeight().heightIn(min = 48.dp),
                    shape = RoundedCornerShape(start, end, end, start), color = fill,
                    contentColor = if (active) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant) {
                    Box(Modifier.selectable(active, role = Role.RadioButton, onClick = { selected = modes[i] }).padding(4.dp),
                        contentAlignment = Alignment.Center) { Text(label, style = MaterialTheme.typography.labelLarge) }
                }
            }
        }
    }
    if (mode == "count") {
        val less = stringResource(R.string.flow_less)
        val more = stringResource(R.string.flow_more)
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.agent_next_calls_value, count))
                Hint(stringResource(R.string.flow_plus, count - 1))
            }
            IconButton(onClick = { count-- }, enabled = count > 2, modifier = Modifier.semantics { contentDescription = less }) { Text("−") }
            IconButton(onClick = { count++ }, enabled = count < 1_000_000, modifier = Modifier.semantics { contentDescription = more }) { Text("+") }
        }
    }
    val actions = remember { BringIntoViewRequester() }
    var editing by remember(mode) { mutableStateOf(false) }
    val keyboard = WindowInsets.ime.getBottom(LocalDensity.current)
    LaunchedEffect(keyboard, editing) {
        if (editing && keyboard > 0) {
            withFrameNanos { }
            actions.bringIntoView()
        }
    }
    if (mode == "budget" || mode == "trust") {
        if (mode == "trust") Hint(t(Text.TrustHint))
        OutlinedTextField(if (mode == "trust") alert else budget,
            { if (mode == "trust") alert = it else budget = it }, Modifier.fillMaxWidth().onFocusChanged { editing = it.isFocused },
            label = { Text(t(if (mode == "trust") Text.Trust else Text.Budget) + " (USD)") },
            singleLine = true, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal))
    }
    val result = runCatching {
        when (mode) {
            "once" -> null
            "count" -> policy(mode, count.toString())
            "trust" -> policy(mode, alert)
            else -> {
                val floor = request.text("estimated_usd").ifBlank { "0" }
                require(budget.toBigDecimal() >= floor.toBigDecimal())
                if (request.isAgentRequest()) agentPolicyRequest(mode, budget, true, floor) else policy(mode, budget)
            }
        }
    }
    val label = when (mode) {
        "count" -> stringResource(allowLabel(mode), count)
        "trust", "budget" -> if (result.isSuccess) {
            stringResource(allowLabel(mode), "$" + if (mode == "trust") alert else budget)
        } else t(Text.Allow)
        else -> stringResource(allowLabel(mode))
    }
    if (result.isFailure && (if (mode == "budget") budget else alert).isNotBlank()) Hint(t(Text.InvalidAmount))
    val deny: @Composable (Modifier) -> Unit = { modifier ->
        OutlinedButton(onClick = { decide(false, null) }, enabled = ready, modifier = modifier.heightIn(min = 52.dp)) {
            Text(stringResource(R.string.agent_deny_action))
        }
    }
    val allow: @Composable (Modifier) -> Unit = { modifier ->
        Button(onClick = { decide(true, result.getOrThrow()) }, enabled = ready && eligible && mode in modes && result.isSuccess,
            modifier = modifier.heightIn(min = 52.dp).bringIntoViewRequester(actions)) {
            Text(label)
        }
    }
    if (large) {
        deny(Modifier.fillMaxWidth())
        allow(Modifier.fillMaxWidth())
    } else Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        deny(Modifier.weight(1f))
        allow(Modifier.weight(2f))
    }
}
