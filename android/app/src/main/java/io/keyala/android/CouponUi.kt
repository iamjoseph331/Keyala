package io.keyala.android

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.clickable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.Alignment
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull

@Composable
fun CouponScreens(controller: CouponController) {
    val state by controller.state.collectAsStateWithLifecycle()
    if (!state.visible) return
    Dialog(
        onDismissRequest = controller::back,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    TextButton(onClick = controller::back) { Text(stringResource(R.string.coupon_back)) }
                    TextButton(onClick = { controller.close(abandon = !state.signedIn) }) { Text(stringResource(R.string.coupon_close)) }
                }
                Text(stringResource(R.string.coupon_title), style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold)
                if (state.loading) LinearProgressIndicator(Modifier.fillMaxWidth())
                if (state.uncertain) CouponPanel {
                    CouponHint(stringResource(R.string.coupon_uncertain_hint))
                    OutlinedButton(onClick = controller::refresh, enabled = !state.loading, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.coupon_check_result)) }
                }
                state.error?.let { CouponError(it, controller::refresh) }
                if (!state.signedIn) {
                    CouponPanel {
                        Text(stringResource(R.string.coupon_sign_in), style = MaterialTheme.typography.titleLarge)
                        CouponHint(stringResource(R.string.coupon_sign_in_hint))
                        Button(onClick = { controller.close() }, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.coupon_continue_sign_in)) }
                    }
                } else if (state.selected != null || state.preview?.get("coupon") is JsonObject) {
                    CouponDetail(state.selected ?: state.preview!!.obj("coupon"), controller, state.loading, state.uncertain)
                } else if (state.preview != null) {
                    key(state.code) { CouponPreviewScreen(state.preview!!, state.claiming, state.loading, state.uncertain, controller) }
                } else {
                    if (state.code != null) {
                        CouponPanel {
                            Text(stringResource(R.string.coupon_code_title), style = MaterialTheme.typography.titleLarge)
                            CouponHint(state.code!!)
                        }
                    }
                    if (state.code == null && state.coupons.isEmpty() && !state.loading && state.error == null) CouponPanel { CouponHint(stringResource(R.string.coupon_empty)) }
                    if (state.code == null) state.coupons.forEach { coupon -> CouponCreditCard(coupon) { controller.select(coupon) } }
                    OutlinedButton(onClick = controller::refresh, enabled = !state.loading, modifier = Modifier.fillMaxWidth()) {
                        Text(stringResource(if (state.loading) R.string.coupon_loading else R.string.coupon_refresh))
                    }
                }
            }
        }
    }
}

@Composable private fun CouponPreviewScreen(preview: JsonObject, claiming: Boolean, loading: Boolean, uncertain: Boolean, controller: CouponController) {
    val app = preview.obj("app")
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        CouponReceipt(preview, app.text("name"))
        CouponHint(stringResource(R.string.coupon_no_personal_key))
        CouponHint(stringResource(R.string.coupon_phone_approval))
        CouponHint(stringResource(R.string.coupon_stops_when_done))
        val claimable = preview.flag("claimable") && !claiming && !loading && !uncertain
        Button(onClick = controller::claim, enabled = claimable, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(if (claiming) R.string.coupon_claiming else if (uncertain) R.string.coupon_check_result else R.string.coupon_claim))
        }
        if (uncertain) CouponHint(stringResource(R.string.coupon_uncertain_hint))
        else if (!preview.flag("claimable")) CouponHint(stringResource(R.string.coupon_unavailable))
    }
}

@Composable private fun CouponReceipt(preview: JsonObject, appName: String) {
    var back by remember { mutableStateOf(false) }
    val app = preview.obj("app")
    CouponPanel {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(app.text("name").ifBlank { appName }, textAlign = TextAlign.Center, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
        Text(stringResource(R.string.coupon_sponsored_by), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(couponMoney(preview["per_coupon_usd"]), style = MaterialTheme.typography.displaySmall.copy(fontFamily = FontFamily.SansSerif, fontSize = 52.sp), fontWeight = FontWeight.Medium)
        Text(stringResource(R.string.coupon_amount), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        CouponOnlyIn(app.text("name"))
        }
        CouponDashedDivider()
        val stateLabel = stringResource(if (back) R.string.coupon_receipt_back_state else R.string.coupon_receipt_front_state)
        OutlinedButton(onClick = { back = !back }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)
            .semantics { stateDescription = stateLabel }) {
            Text(stringResource(if (back) R.string.coupon_show_details else R.string.coupon_show_steps))
        }
        if (back) {
            CouponHint(stringResource(R.string.coupon_step_one))
            CouponHint(stringResource(R.string.coupon_step_two))
            CouponHint(stringResource(R.string.coupon_step_three))
        } else {
            CouponField(stringResource(R.string.coupon_provider), providerTitle(preview.text("vendor")))
            CouponField(stringResource(R.string.coupon_models), preview.arrayText("models"))
            CouponField(stringResource(R.string.coupon_validity), preview.text("validity_days"))
            CouponField(stringResource(R.string.coupon_claim_deadline), localizedCouponDate(preview.text("claim_deadline")))
        }
    }
}

@Composable private fun CouponOnlyIn(appName: String) {
    Surface(color = androidx.compose.ui.graphics.Color(0xFFE7EFE3), contentColor = androidx.compose.ui.graphics.Color(0xFF23472F), shape = RoundedCornerShape(12.dp)) {
        Row(Modifier.padding(horizontal = 14.dp, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("🔒", Modifier.clearAndSetSemantics {})
            Text(stringResource(R.string.coupon_only_in, appName), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
        }
    }
}

@Composable private fun CouponDashedDivider() {
    val divider = MaterialTheme.colorScheme.outlineVariant
    Canvas(Modifier.fillMaxWidth().height(12.dp)) {
        drawLine(color = divider, start = androidx.compose.ui.geometry.Offset(0f, size.height / 2), end = androidx.compose.ui.geometry.Offset(size.width, size.height / 2), strokeWidth = 2.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(8.dp.toPx(), 6.dp.toPx())), cap = StrokeCap.Round)
    }
}

@Composable private fun CouponDetail(coupon: JsonObject, controller: CouponController, loading: Boolean, uncertain: Boolean) {
    val app = coupon.obj("app")
    CouponPanel {
        CouponCreditCard(coupon)
        CouponField(stringResource(R.string.coupon_app), app.text("name"))
        CouponField(stringResource(R.string.coupon_provider), providerTitle(coupon.text("vendor")))
        CouponField(stringResource(R.string.coupon_models), coupon.arrayText("models"))
        CouponField(stringResource(R.string.coupon_remaining), couponMoney(coupon["remaining_usd"]))
        CouponField(stringResource(R.string.coupon_status), couponStatus(coupon.text("status")))
        CouponField(stringResource(R.string.coupon_expires), localizedCouponDate(coupon.text("expires_at")))
        if (uncertain) CouponHint(stringResource(R.string.coupon_uncertain_hint))
        OutlinedButton(onClick = controller::refresh, enabled = !loading, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(if (loading) R.string.coupon_loading else R.string.coupon_refresh))
        }
    }
}

@Composable fun CouponCreditCard(coupon: JsonObject, compact: Boolean = false, onClick: (() -> Unit)? = null) {
    val remaining = couponMoney(coupon["remaining_usd"])
    val active = coupon.text("status") == "active"
    val container = if (active) androidx.compose.ui.graphics.Color(0xFF315F43) else MaterialTheme.colorScheme.surface
    val content = if (active) androidx.compose.ui.graphics.Color.White else MaterialTheme.colorScheme.onSurfaceVariant
    val app = coupon.obj("app").text("name")
    val semanticsStatus = couponStatus(coupon.text("status"))
    Card(modifier = Modifier.fillMaxWidth().then(if (onClick == null) Modifier else Modifier.clickable(role = Role.Button, onClick = onClick))
        .semantics { stateDescription = semanticsStatus }, shape = RoundedCornerShape(20.dp), colors = CardDefaults.cardColors(containerColor = container)) {
        Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(7.dp)) {
            if (compact) {
                Text(stringResource(R.string.flow_coupon) + "   " + remaining, style = MaterialTheme.typography.titleMedium, color = content)
                CouponOnlyIn(app)
                if (!active) Text(semanticsStatus, color = content)
                return@Column
            }
            Text(stringResource(R.string.coupon_credit_card), style = MaterialTheme.typography.labelLarge, color = content)
            Text(stringResource(R.string.coupon_remaining), style = MaterialTheme.typography.bodyMedium, color = content)
            Text(remaining, style = MaterialTheme.typography.headlineMedium.copy(fontFamily = FontFamily.SansSerif), fontWeight = FontWeight.Bold, color = content)
            CouponOnlyIn(app)
            Text(stringResource(R.string.coupon_expires) + ": " + localizedCouponDate(coupon.text("expires_at")), style = MaterialTheme.typography.bodyMedium, color = content)
            Text(semanticsStatus, style = MaterialTheme.typography.labelLarge, color = content)
        }
    }
}

@Composable private fun CouponError(error: String, retry: () -> Unit) {
    val message = stringResource(when (error) {
        "coupon_not_found", "http_404" -> R.string.coupon_error_not_found
        "coupon_revoked" -> R.string.coupon_error_revoked
        "coupon_expired", "http_410" -> R.string.coupon_error_expired
        "coupon_exhausted", "http_402" -> R.string.coupon_error_exhausted
        "coupon_claim_limit", "http_409" -> R.string.coupon_error_limit
        "coupon_model_not_allowed", "coupon_policy_required" -> R.string.coupon_error_ineligible
        "mock_account_restricted", "http_403" -> R.string.coupon_error_restricted
        "network_error", "http_502", "http_503", "http_504" -> R.string.coupon_error_network
        else -> R.string.coupon_error_generic
    })
    CouponPanel {
        Text(stringResource(R.string.coupon_error_title), style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.error)
        CouponHint(message)
        OutlinedButton(onClick = retry, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.coupon_retry)) }
    }
}

@Composable private fun CouponPanel(content: @Composable ColumnScope.() -> Unit) {
    Card(Modifier.fillMaxWidth(), shape = RoundedCornerShape(18.dp), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content)
    }
}

@Composable private fun CouponField(label: String, value: String) {
    if (value.isNotBlank()) Text("$label: $value", style = MaterialTheme.typography.bodyLarge)
}

@Composable private fun CouponHint(text: String) {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

private fun JsonObject.arrayText(key: String): String = (get(key) as? kotlinx.serialization.json.JsonArray)
    ?.mapNotNull { (it as? kotlinx.serialization.json.JsonPrimitive)?.contentOrNull }
    ?.joinToString(", ").orEmpty()

@Composable private fun couponStatus(status: String): String = stringResource(when (status) {
    "active" -> R.string.coupon_status_active
    "expired" -> R.string.coupon_status_expired
    "revoked" -> R.string.coupon_status_revoked
    "exhausted" -> R.string.coupon_status_exhausted
    else -> R.string.coupon_status_unknown
})

private fun couponMoney(value: kotlinx.serialization.json.JsonElement?): String =
    (value as? kotlinx.serialization.json.JsonPrimitive)?.contentOrNull?.toBigDecimalOrNull()?.let {
        val number = it.setScale(6, java.math.RoundingMode.HALF_UP).stripTrailingZeros()
        "US$" + number.setScale(maxOf(2, number.scale())).toPlainString()
    } ?: "—"

@Composable private fun localizedCouponDate(raw: String): String =
    couponDate(raw, locale = LocalConfiguration.current.locales[0])
