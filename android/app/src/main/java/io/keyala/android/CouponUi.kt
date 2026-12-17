package io.keyala.android

import androidx.compose.foundation.layout.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.material3.Text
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
fun CouponScreens(vm: KeyalaViewModel) {
    val controller = vm.coupons
    val history by vm.history.collectAsStateWithLifecycle()
    val state by controller.state.collectAsStateWithLifecycle()
    if (!state.visible) return
    Dialog(
        onDismissRequest = controller::back,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            val detail = state.selected ?: state.preview?.get("coupon") as? JsonObject
            val scroll = rememberScrollState()
            LaunchedEffect(detail?.text("id"), state.code) { scroll.scrollTo(0) }
            Column(Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(scroll).padding(18.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                FlowTitle(detail?.obj("app")?.text("name") ?: stringResource(if (state.code == null) R.string.shell_coupons else R.string.flow_coupon), controller::back) {
                    if (state.signedIn) IconButton(onClick = controller::refresh, enabled = !state.loading && !state.claiming) {
                        HomeIcon(R.drawable.ic_refresh, t(Text.Refresh))
                    }
                }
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
                } else if (detail != null) {
                    CouponDetail(detail, state.preview)
                    RecentActivity(history.filter { detail.text("id").isNotBlank() && it.obj("coupon").text("id") == detail.text("id") },
                        vm::showRequest, if (vm.hasMoreHistory.collectAsStateWithLifecycle().value) vm::moreHistory else null)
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
                }
            }
        }
    }
}

@Composable private fun CouponPreviewScreen(preview: JsonObject, claiming: Boolean, loading: Boolean, uncertain: Boolean, controller: CouponController) {
    val app = preview.obj("app")
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        CouponReceipt(preview, app.text("name"))
        val claimable = preview.flag("claimable") && !claiming && !loading && !uncertain
        Button(onClick = controller::claim, enabled = claimable, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(if (claiming) R.string.coupon_claiming else if (uncertain) R.string.coupon_check_result else R.string.coupon_claim))
        }
        if (uncertain) CouponHint(stringResource(R.string.coupon_uncertain_hint))
        else if (!preview.flag("claimable")) CouponHint(stringResource(R.string.coupon_unavailable))
    }
}

@Composable private fun CouponReceipt(preview: JsonObject, appName: String) {
    var back by rememberSaveable { mutableStateOf(false) }
    val angle by animateFloatAsState(if (back) 180f else 0f, tween(360), label = "coupon flip")
    val label = stringResource(if (back) R.string.coupon_receipt_back_state else R.string.coupon_receipt_front_state)
    val background = MaterialTheme.colorScheme.background
    val validity = preview.text("validity_days").takeIf { it.toIntOrNull() != null }?.let { stringResource(R.string.hub_days, it) }
    Spacer(Modifier.height(24.dp))
    Surface(onClick = { back = !back }, modifier = Modifier.fillMaxWidth().graphicsLayer {
        rotationY = if (angle < 90f) angle else angle - 180f
        cameraDistance = 12f * density
    }.semantics { stateDescription = label }, color = LocalAccent.current.deep, contentColor = Color.White, shape = RoundedCornerShape(26.dp)) {
        Box(contentAlignment = Alignment.CenterStart) {
            Column(Modifier.fillMaxWidth().heightIn(min = 286.dp).padding(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically)) {
                if (angle < 90f) {
                    Text(stringResource(R.string.coupon_sponsored_by), style = MaterialTheme.typography.labelLarge)
                    Text(appName, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                    Text(couponMoney(preview["per_coupon_usd"]), style = MaterialTheme.typography.displayMedium, fontWeight = FontWeight.Bold)
                } else {
                    Text(stringResource(R.string.coupon_only_in, appName), style = MaterialTheme.typography.titleLarge)
                    Text(t(Text.Ask))
                    Text(stringResource(R.string.hub_never))
                    Text(providerTitle(preview.text("vendor")) + "  " + preview.arrayText("models"))
                }
                if (validity != null) Text(validity, style = MaterialTheme.typography.titleMedium)
            }
            Canvas(Modifier.matchParentSize()) {
                drawCircle(background, 12.dp.toPx(), androidx.compose.ui.geometry.Offset(0f, size.height / 2))
                drawCircle(background, 12.dp.toPx(), androidx.compose.ui.geometry.Offset(size.width, size.height / 2))
            }
        }
    }
    Text(stringResource(R.string.hub_flip), Modifier.fillMaxWidth(), textAlign = TextAlign.Center, style = MaterialTheme.typography.labelLarge)
    CouponField(stringResource(R.string.coupon_claim_deadline), localizedCouponDate(preview.text("claim_deadline")))
}

@Composable private fun CouponOnlyIn(appName: String) {
    Surface(color = androidx.compose.ui.graphics.Color(0xFFE7EFE3), contentColor = androidx.compose.ui.graphics.Color(0xFF23472F), shape = RoundedCornerShape(12.dp)) {
        Row(Modifier.padding(horizontal = 14.dp, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("🔒", Modifier.clearAndSetSemantics {})
            Text(stringResource(R.string.coupon_only_in, appName), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
        }
    }
}

internal fun JsonObject.couponFraction(original: java.math.BigDecimal?): Float? {
    val remaining = decimal("remaining_usd") ?: return null
    if (original == null || original.signum() <= 0 || remaining.signum() < 0 || remaining > original) return null
    return remaining.divide(original, 6, java.math.RoundingMode.HALF_UP).toFloat()
}

@Composable private fun CouponDetail(coupon: JsonObject, preview: JsonObject?) {
    val total = coupon.decimal("per_coupon_usd") ?: preview?.decimal("per_coupon_usd")
    val fraction = coupon.couponFraction(total)?.takeIf { androidx.compose.ui.platform.LocalDensity.current.fontScale < 1.5f }
    val track = MaterialTheme.colorScheme.surfaceVariant
    val ink = MaterialTheme.colorScheme.primary
    Box(Modifier.fillMaxWidth().heightIn(min = 214.dp), contentAlignment = Alignment.Center) {
        if (fraction != null) Canvas(Modifier.size(202.dp)) {
            val stroke = Stroke(width = 12.dp.toPx(), cap = StrokeCap.Round)
            drawCircle(track, style = stroke)
            drawArc(ink, -90f, 360f * fraction, false, style = stroke)
        }
        Column(Modifier.widthIn(max = if (fraction != null) 156.dp else 280.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(stringResource(R.string.hub_left))
            Text(couponMoney(coupon["remaining_usd"]), style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Bold)
            if (fraction != null) Text("/ " + money(kotlinx.serialization.json.JsonPrimitive(total)))
            Text(couponStatus(coupon.text("status")))
        }
    }
    Panel {
        PanelRow(stringResource(R.string.coupon_expires), localizedCouponDate(coupon.text("expires_at")))
        PanelRow(stringResource(R.string.hub_paid), stringResource(R.string.hub_sponsor))
        PanelRow(providerTitle(coupon.text("vendor")), coupon.arrayText("models"), vendor = coupon.text("vendor"))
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
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                CompositionLocalProvider(LocalContentColor provides content) { HomeIcon(R.drawable.ic_ticket) }
                Text(app, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = content)
                if (!active) Text(semanticsStatus, color = content, modifier = Modifier.widthIn(max = 104.dp))
            }
            Text(remaining, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Bold, color = content)
            Text(stringResource(R.string.coupon_expires) + "  " + localizedCouponDate(coupon.text("expires_at")), style = MaterialTheme.typography.bodySmall, color = content)
            coupon.couponFraction(coupon.decimal("per_coupon_usd"))?.let { fraction ->
                LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth(), color = content, trackColor = content.copy(alpha = .25f))
            }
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
