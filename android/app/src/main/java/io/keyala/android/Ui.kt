@file:OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
package io.keyala.android

import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.Lifecycle
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.keyala.android.platform.Identity
import kotlinx.serialization.json.*
import androidx.compose.ui.semantics.contentDescription

@Composable fun KeyalaApp(vm: KeyalaViewModel, identity: Identity, open: (String) -> Unit, notifications: () -> Unit) {
    val dark = isSystemInDarkTheme()
    val activity = androidx.activity.compose.LocalActivity.current
    val view = androidx.compose.ui.platform.LocalView.current
    SideEffect {
        activity?.let {
            androidx.core.view.WindowCompat.getInsetsController(it.window, view).apply {
                isAppearanceLightStatusBars = !dark
                isAppearanceLightNavigationBars = !dark
            }
        }
    }
    val accent = LocalAccent.current
    val primary = if (dark) accent.bright else accent.ink
    val colors = if (dark) darkColorScheme(
        primary = primary, onPrimary = AgentColors.buttonTextDark,
        secondary = primary, onSecondary = AgentColors.buttonTextDark,
        secondaryContainer = lerp(AgentColors.panelDark, accent.bright, 0.18f), onSecondaryContainer = AgentColors.creamDark,
        surface = AgentColors.panelDark, onSurface = AgentColors.creamDark,
        background = AgentColors.navyDark, onBackground = AgentColors.creamDark,
        surfaceVariant = Color(0xFF302D28), onSurfaceVariant = AgentColors.mutedDark,
        outlineVariant = AgentColors.lineDark, error = AgentColors.warningDark,
    ) else lightColorScheme(
        primary = primary, onPrimary = Color.White,
        secondary = primary, onSecondary = Color.White,
        secondaryContainer = lerp(Color.White, accent.bright, 0.48f), onSecondaryContainer = AgentColors.creamLight,
        surface = AgentColors.panelLight, onSurface = AgentColors.creamLight,
        background = AgentColors.navyLight, onBackground = AgentColors.creamLight,
        surfaceVariant = AgentColors.codeLight, onSurfaceVariant = Color(0xFF655F57),
        outlineVariant = AgentColors.lineLight, error = AgentColors.warningLight,
    )
    MaterialTheme(colorScheme = colors.copy(
        surfaceContainer = colors.surface, surfaceContainerLow = colors.surface,
        surfaceContainerHigh = colors.surface, surfaceContainerHighest = colors.surface,
        surfaceContainerLowest = colors.surface, surfaceTint = Color.Transparent,
        primaryContainer = colors.primary, onPrimaryContainer = colors.onPrimary,
        outline = colors.onSurfaceVariant,
    )) {
        val session by vm.session.collectAsStateWithLifecycle()
        val server by vm.server.collectAsStateWithLifecycle()
        val origin by vm.server.collectAsStateWithLifecycle()
        key(origin, session?.user?.id) {
        val busy by vm.busy.collectAsStateWithLifecycle()
        val error by vm.error.collectAsStateWithLifecycle()
        val detail by vm.detail.collectAsStateWithLifecycle()
        val preview by vm.preview.collectAsStateWithLifecycle()
        val link by vm.link.collectAsStateWithLifecycle()
        val linkLoading by vm.linkLoading.collectAsStateWithLifecycle()
        val linkLoadError by vm.linkLoadError.collectAsStateWithLifecycle()
        val couponState by vm.coupons.state.collectAsStateWithLifecycle()
        val connectedAgent by vm.connectedAgentLabel.collectAsStateWithLifecycle()
        val pendingAgentConnect by vm.pendingAgentConnectCode.collectAsStateWithLifecycle()
        val unread by vm.unread.collectAsStateWithLifecycle()
        val destination by vm.inboxDestination.collectAsStateWithLifecycle()
        var past by remember { mutableStateOf(false) }
        var menu by remember { mutableStateOf(false) }
        val scroll = rememberScrollState()
        var nested by remember { mutableStateOf(false) }
        var tab by rememberSaveable { mutableIntStateOf(0) }
        val entrance = remember { androidx.compose.animation.core.Animatable(1f) }
        LaunchedEffect(tab) {
            entrance.snapTo(0f)
            entrance.animateTo(1f, androidx.compose.animation.core.tween(260))
        }
        LaunchedEffect(destination) {
            destination?.let {
                tab = 0
                past = it
                scroll.scrollTo(0)
                vm.inboxDestination.value = null
            }
        }
        val widgetTab by vm.widgetTab.collectAsStateWithLifecycle()
        LaunchedEffect(widgetTab, session) {
            if (session != null && widgetTab != null) {
                tab = if (widgetTab == "wallet") 2 else 0
                vm.widgetTab.value = null
            }
        }
        var serverDialog by remember { mutableStateOf(false) }
        var codeDialog by remember { mutableStateOf(false) }
        var scanning by remember { mutableStateOf(false) }
        val scan: () -> Unit = { scanning = true }
        val titles = listOf(stringResource(R.string.inbox_title), t(Text.Apps), t(Text.Keys), t(Text.Settings))
        val icons = listOf(R.drawable.ic_inbox, R.drawable.ic_apps, R.drawable.ic_key, R.drawable.ic_settings)
        var agentConnectDialog by remember { mutableStateOf(false) }
        var agentConnectCode by remember { mutableStateOf("") }
        var deferLinkForKey by remember { mutableStateOf(false) }
        var passwordLogin by remember { mutableStateOf(false) }
        val snackbarState = remember { SnackbarHostState() }
        val connectedName = connectedAgent.orEmpty().ifBlank { androidx.compose.ui.res.stringResource(R.string.agent_badge) }
        val connectedToast = androidx.compose.ui.res.stringResource(R.string.agent_connected_toast, connectedName)
        val connectContentDescription = androidx.compose.ui.res.stringResource(R.string.agent_connect_title)
        LaunchedEffect(tab) { scroll.scrollTo(0); menu = false; if (tab != 2) deferLinkForKey = false }
        LaunchedEffect(pendingAgentConnect, session) {
            if (session != null && pendingAgentConnect != null) {
                agentConnectCode = pendingAgentConnect.orEmpty()
                agentConnectDialog = true
            }
        }
        LaunchedEffect(connectedAgent) {
            if (connectedAgent != null) {
                kotlinx.coroutines.withTimeoutOrNull(CONNECTED_TOAST_MILLIS) {
                    snackbarState.showSnackbar(connectedToast, duration = SnackbarDuration.Indefinite)
                }
                vm.connectedAgentLabel.value = null
            }
        }
        val verify: suspend () -> Boolean = { !vm.vault.requireDeviceAuth || identity.verifyDevice() }
        Scaffold(
            snackbarHost = { SnackbarHost(snackbarState) },
            topBar = {
                if (session != null) PageTitle(titles[tab]) {
                    IconButton(onClick = vm::refreshFromToolbar) { HomeIcon(R.drawable.ic_refresh, t(Text.Refresh)) }
                    if (tab == 1) Box {
                        FilledIconButton(onClick = { menu = true }) { HomeIcon(R.drawable.ic_plus, connectContentDescription) }
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            DropdownMenuItem(text = { Text(t(Text.Scan)) }, onClick = { menu = false; scan() })
                            DropdownMenuItem(text = { Text(stringResource(R.string.pair_manual)) }, onClick = {
                                menu = false
                                agentConnectCode = "KY-"
                                agentConnectDialog = true
                            })
                        }
                    }
                } else Spacer(Modifier.statusBarsPadding())
            },
            bottomBar = {
                if (session != null) NavigationBar(containerColor = colors.surface, tonalElevation = 0.dp) {
                    titles.forEachIndexed { index, label ->
                        NavigationBarItem(selected = tab == index, onClick = { tab = index },
                            colors = NavigationBarItemDefaults.colors(selectedIconColor = colors.primary, selectedTextColor = colors.primary),
                            icon = { BadgedBox(badge = { if (index == 0) UnreadBadge(unread) }) { HomeIcon(icons[index]) } },
                            label = { Text(label) })
                    }
                }
            },
        ) { padding ->
            Column(Modifier.padding(padding).fillMaxSize()) {
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                val paging = session != null && !busy && !menu && !nested && !deferLinkForKey
                Column(Modifier.fillMaxSize().graphicsLayer {
                    alpha = 0.6f + 0.4f * entrance.value
                    translationY = (1f - entrance.value) * 12.dp.toPx()
                }.pointerInput(tab, paging) {
                    if (!paging) return@pointerInput
                    var distance = 0f
                    detectHorizontalDragGestures(
                        onDragStart = { distance = 0f },
                        onHorizontalDrag = { _, delta -> distance += delta },
                        onDragEnd = {
                            if (kotlin.math.abs(distance) >= 72.dp.toPx()) {
                                tab = (tab + if (distance < 0) 1 else -1).coerceIn(0, 3)
                            }
                        },
                    )
                }.verticalScroll(scroll).padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    if (session == null) {
                        val methods by vm.methods.collectAsStateWithLifecycle()
                        var more by remember { mutableStateOf(false) }
                        WelcomeHero { more = true }
                        if (link != null || couponState.code != null || pendingAgentConnect != null) Hint(t(Text.LoginPending))
                        val google = methods.flag("google") && BuildConfig.GOOGLE_WEB_CLIENT_ID.isNotBlank()
                        val passkey = supportedPasskeys(server, methods)
                        if (google) {
                            Action(Text.Google, !busy) { vm.signIn("google") { json("id_token" to identity.google()) } }
                            Hint(stringResource(R.string.google_independent))
                        }
                        if (passkey) SignInAction(Text.Passkey, R.drawable.ic_key, !busy) {
                            vm.signIn("passkey") { api -> identity.passkey(api.call("POST", "/v1/auth/passkey/options").jsonObject) }
                        }
                        if (!google && !passkey && methods.isNotEmpty()) {
                            SignInAction(Text.OperatorLogin, R.drawable.ic_key, !busy) { passwordLogin = true }
                        } else if (BuildConfig.DEBUG) {
                            OutlinedButton(onClick = { passwordLogin = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 50.dp)) {
                                Text(t(Text.OperatorLogin))
                            }
                        }
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceEvenly) {
                            TextButton(onClick = scan, modifier = Modifier.weight(1f)) {
                                HomeIcon(R.drawable.ic_scan)
                                Spacer(Modifier.width(6.dp))
                                Text(t(Text.Scan))
                            }
                            VerticalDivider(Modifier.height(18.dp))
                            TextButton(onClick = { codeDialog = true }, modifier = Modifier.weight(1f)) {
                                Text(stringResource(R.string.manual_short))
                            }
                        }
                        if (BuildConfig.DEBUG || server != BuildConfig.DEFAULT_SERVER) {
                            TextButton(onClick = { serverDialog = true }, modifier = Modifier.align(Alignment.CenterHorizontally)) {
                                Text(server, style = MaterialTheme.typography.labelMedium)
                            }
                        }
                        Box(Modifier.align(Alignment.CenterHorizontally)) { PrivacyDetails() }
                        if (more) AlertDialog(onDismissRequest = { more = false },
                            title = { Text(stringResource(R.string.more_options)) },
                            text = { Column(Modifier.verticalScroll(rememberScrollState())) {
                                TextButton(onClick = { more = false; serverDialog = true }) { Text(t(Text.Server) + "  " + server) }
                                TextButton(onClick = { more = false; passwordLogin = true }) { Text(t(Text.OperatorLogin)) }
                                ReportButton(vm)
                                Hint(t(Text.KeyPrivacy))
                                Spacer(Modifier.height(16.dp))
                                Hint(stringResource(R.string.about_project))
                            } }, confirmButton = { TextButton(onClick = { more = false }) { Text(t(Text.Close)) } })
                    } else {
                        if (link != null && preview == null) {
                            if (link?.kind == "connect") {
                                Receipt {
                                    if (linkLoading) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                        CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                                        Hint(androidx.compose.ui.res.stringResource(R.string.agent_connect_preview_loading))
                                    } else if (linkLoadError == "invalid_link") Hint(androidx.compose.ui.res.stringResource(R.string.agent_connect_invalid_code))
                                    else if (linkLoadError != null) Hint(androidx.compose.ui.res.stringResource(R.string.agent_connect_preview_error))
                                    if (linkLoadError != null) TextButton(onClick = vm::loadLink, enabled = !linkLoading, modifier = Modifier.heightIn(min = 48.dp)) { androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.agent_retry_preview)) }
                                    TextButton(onClick = vm::closeLink, modifier = Modifier.heightIn(min = 48.dp)) { androidx.compose.material3.Text(t(Text.Cancel)) }
                                }
                            } else {
                                Hint(t(Text.LoginPending)); TextButton(onClick = vm::closeLink) { androidx.compose.material3.Text(t(Text.Cancel)) }
                            }
                        }
                        when (tab) {
                            0 -> RequestList(vm, past, unread, scan, { tab = 2 }) { past = it; vm.recentActivity.value = null }
                            1 -> GrantList(vm, verify, scan, { codeDialog = true })
                            2 -> WalletScreen(vm, verify, open, scan) { nested = it }
                            3 -> Settings(vm, identity, verify, notifications, { serverDialog = true }) { nested = it }
                        }
                    }
                }
            }
        }
        ScannerHost(scanning, { scanning = false }, { scanning = false; codeDialog = true }, vm::receive)
        if (couponState.visible) CouponScreens(vm.coupons)
        if (serverDialog) InputDialog(Text.Server, Text.Server, server, Text.ServerHint, onDismiss = { serverDialog = false }) { vm.changeServer(it); serverDialog = false }
        if (codeDialog) InputDialog(Text.EnterCode, Text.EnterCode, "", null, onDismiss = { codeDialog = false }) {
            codeDialog = false
            if (it.contains("://") || it.startsWith("KC-")) vm.receive(it)
            else if (pairingCode(it) != null) { agentConnectCode = pairingCode(it).orEmpty(); agentConnectDialog = true }
            else vm.code(it)
        }
        if (agentConnectDialog) AgentConnectEntry(agentConnectCode, server, onDismiss = { agentConnectDialog = false; vm.clearPendingAgentConnectCode() }) { value ->
            agentConnectDialog = false
            if (value.startsWith("KC-")) { vm.clearPendingAgentConnectCode(); vm.receive(value) } else vm.reviewConnectCode(value)
        }
        if (passwordLogin) PasswordLogin(vm) { passwordLogin = false }
        if (detail != null && session != null) key(vm.requestRevision) { RequestDialog(vm, detail!!, vm.requestRevision, verify) }
        if (preview != null && link != null && session != null && !(tab == 2 && deferLinkForKey)) key(vm.linkRevision) { LinkDialog(vm, link!!, preview!!, vm.linkRevision, verify) { deferLinkForKey = true; tab = 2 } }
        var report by remember(session, server) { mutableStateOf<ReportContext?>(null) }
        report?.let { SupportReport(it, server) { report = null } }
        if (error != null && report == null) AlertDialog(dismissButton = {
            TextButton(onClick = { report = ReportContext(error = error); vm.error.value = null }) {
                androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.report_problem))
            }
        }, onDismissRequest = { vm.error.value = null }, title = { androidx.compose.material3.Text(t(Text.Error)) }, text = { androidx.compose.material3.Text(errorText(error!!)) }, confirmButton = { TextButton(onClick = { vm.error.value = null }) { androidx.compose.material3.Text(t(Text.Okay)) } })
        }
    }
}
@Composable private fun errorText(value: String): String {
    val policyError = parseAgentPolicyError(value)
    val code = policyError?.code ?: value
    val localized = androidx.compose.ui.res.stringResource(when(code) {
    "coupon_not_found" -> R.string.coupon_error_not_found
    "coupon_revoked" -> R.string.coupon_error_revoked
    "coupon_expired" -> R.string.coupon_error_expired
    "coupon_exhausted" -> R.string.coupon_error_exhausted
    "coupon_claim_limit" -> R.string.coupon_error_limit
    "coupon_model_not_allowed", "coupon_policy_required" -> R.string.coupon_error_ineligible
    "mock_account_restricted" -> R.string.coupon_error_restricted
    "trust_not_allowed" -> R.string.error_trust_not_allowed
    "policy_not_allowed_yet" -> R.string.error_policy_not_allowed_yet
    "no_credentials" -> R.string.error_no_credentials
    "passkey_association" -> R.string.passkey_association
    "google_not_configured" -> R.string.google_not_configured
    "logout_unconfirmed" -> R.string.logout_unconfirmed
    "invalid_amount", "Failed requirement." -> R.string.invalid_amount
    "invalid_server", "https_required" -> R.string.error_invalid_server
    "invalid_link" -> R.string.error_invalid_link
    "network_error" -> R.string.error_network
    "reauth_failed" -> R.string.error_reauth_failed
    "invalid_key" -> R.string.error_invalid_key
    "request_in_flight" -> R.string.error_request_in_flight
    "no_key" -> R.string.error_no_key
    "route_changed" -> R.string.error_route_changed
    "provider_changed" -> R.string.provider_changed
    "provider_unavailable" -> R.string.wallet_provider_unavailable
    "provider_permission_required" -> R.string.wallet_provider_permission_required
    "invalid_password" -> R.string.error_invalid_password
    "http_401", "http_403" -> R.string.error_authentication
    "http_404" -> R.string.error_not_found
    "http_409" -> R.string.error_conflict
    "http_410" -> R.string.error_expired
    "http_429" -> R.string.error_rate_limit
    "http_502", "http_503", "http_504" -> R.string.error_unavailable
    else -> R.string.error_generic
})
    return policyError?.let { "$localized\n\n${it.message}" } ?: localized
}
@Composable private fun ServerLabel(vm: KeyalaViewModel) { val server by vm.server.collectAsStateWithLifecycle(); androidx.compose.material3.Text(server, style = MaterialTheme.typography.labelMedium) }
@Composable internal fun Headline(text: String) { androidx.compose.material3.Text(text, fontFamily = FontFamily.Serif, style = MaterialTheme.typography.headlineSmall) }
@Composable internal fun Hint(text: String) { androidx.compose.material3.Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
@Composable internal fun Action(label: Text, enabled: Boolean = true, action: () -> Unit) { Button(onClick = action, enabled = enabled, modifier = Modifier.fillMaxWidth().heightIn(min = 50.dp), shape = RoundedCornerShape(14.dp)) { androidx.compose.material3.Text(t(label)) } }
@Composable internal fun Receipt(content: @Composable ColumnScope.() -> Unit) {
    Surface(Modifier.fillMaxWidth(), shape = RoundedCornerShape(18.dp),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)) {
        Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content)
    }
}
@Composable internal fun Field(label: Text, value: String) { androidx.compose.material3.Text("${t(label)}: $value", style = MaterialTheme.typography.bodyMedium) }
@Composable private fun UnreadBadge(count: Int) {
    unreadLabel(count)?.let { label ->
        Badge(containerColor = Color(0xFFBE2132), contentColor = Color.White) { androidx.compose.material3.Text(label) }
    }
}

@Composable private fun RequestList(vm: KeyalaViewModel, past: Boolean, unread: Int, scan: () -> Unit, keysTab: () -> Unit, select: (Boolean) -> Unit) {
    val pending by vm.requests.collectAsStateWithLifecycle(); val history by vm.history.collectAsStateWithLifecycle()
    val connected by vm.connected.collectAsStateWithLifecycle()
    val recent by vm.recentActivity.collectAsStateWithLifecycle()
    val keys by vm.keys.collectAsStateWithLifecycle()
    val grants by vm.grants.collectAsStateWithLifecycle()
    val badge = unreadLabel(unread)?.let { "  $it" }.orEmpty()
    Segments(t(Text.Pending) + badge, t(Text.History), past, select)
    if (!past) ScanAction(scan)
    val list = if (past) history.filterNot { it.text("status") == "pending" }.sortedByDescending { it.text("id") == recent } else pending
    if (list.isEmpty()) when {
        past -> Guide(R.drawable.ic_history, R.string.no_history, R.string.history_hint)
        keys.isEmpty() -> Guide(R.drawable.ic_key, R.string.first_key, R.string.first_hint) {
            OutlinedButton(onClick = keysTab) { Text(t(Text.AddKey)) }
        }
        grants.none { it.text("revoked_at").isBlank() } -> Guide(R.drawable.ic_apps, R.string.first_app, R.string.first_app_hint)
        else -> Guide(R.drawable.ic_inbox, R.string.caught_up, R.string.caught_hint)
    }
    list.forEach { item ->
        if (item.isAgentRequest()) AgentRequestRow(item) { vm.showRequest(item.text("id")) }
        else Receipt {
            androidx.compose.material3.Text(item.obj("app").text("name"), style = MaterialTheme.typography.titleMedium)
            androidx.compose.material3.Text(item.text("model")); Field(Text.Status, statusText(item.text("status"))); Field(Text.Estimate, money(item["estimated_usd"])); Hint(item.text("created_at"))
            TextButton(onClick = { vm.showRequest(item.text("id")) }) { androidx.compose.material3.Text(t(Text.Review)) }
        }
    }
    if (past && history.isNotEmpty()) Action(Text.More) { vm.moreHistory() }
    if (!connected) Hint(t(Text.Offline))
}
@Composable private fun GrantList(vm: KeyalaViewModel, verify: suspend () -> Boolean, scan: () -> Unit, manual: () -> Unit) {
    val grants by vm.grants.collectAsStateWithLifecycle()
    val keys by vm.keys.collectAsStateWithLifecycle()
    var rebind by remember { mutableStateOf<JsonObject?>(null) }
    var edit by remember { mutableStateOf<JsonObject?>(null) }; var revoke by remember { mutableStateOf<JsonObject?>(null) }
    val agents = grants.filter { it.isAgent() && it.text("revoked_at").isBlank() }
    val apps = grants.filterNot { it.isAgent() }.filter { it.text("revoked_at").isBlank() }
    Destination(stringResource(R.string.coupon_title), R.drawable.ic_ticket, vm.coupons::openList)
    if (agents.isEmpty() && apps.isEmpty()) {
        Guide(R.drawable.ic_apps, R.string.first_app, R.string.first_app_hint) {
            ScanAction(scan)
            TextButton(onClick = manual) { Text(t(Text.EnterCode)) }
        }
    } else Headline(t(Text.ConnectedApps))
    AgentGrantManager(vm, agents, verify)
    apps.forEach { grant -> Receipt {
        androidx.compose.material3.Text(grant.obj("app").text("name"), style = MaterialTheme.typography.titleMedium)
        (grant["coupon"] as? JsonObject)?.let { CouponCreditCard(it) }
        Field(Text.Vendor, providerTitle(grant.text("vendor"))); Field(Text.Billing, providerTitle(grant.text("billing_vendor").ifBlank { grant.text("vendor") })); Field(Text.Policy, policyDescription(grant.obj("policy"))); Field(Text.Actual, money(grant["spent_usd"]))
        if (grant.text("key_id").isNotBlank()) {
            Field(Text.ApiKey, grant.obj("key").takeIf { it.isNotEmpty() }?.let { bound ->
                keyLabel(bound) + if (bound.flag("removed")) " • ${t(Text.KeyRemoved)}" else ""
            } ?: "—")
            TextButton(onClick = { rebind = grant }) { androidx.compose.material3.Text(t(Text.ChangeKey)) }
        }
        BlockedSummary(grant)
        Row { TextButton(onClick = { edit = grant }) { androidx.compose.material3.Text(t(Text.Edit)) }; TextButton(onClick = { revoke = grant }) { androidx.compose.material3.Text(t(Text.Revoke)) } }
    } }
    rebind?.let { grant ->
        KeyPicker(keys, grant.billingVendor(), grant.text("key_id"), { rebind = null }) { id ->
            vm.mutate("PUT", "/v1/me/grants/${grant.text("id")}/key", json("key_id" to id), verify) { rebind = null }
        }
    }
    if (edit != null) PolicyDialog(Text.Edit, edit!!["coupon"] !is JsonObject, false, { edit = null }) { policy -> vm.mutate("PATCH", "/v1/me/grants/${edit!!.text("id")}", buildJsonObject { put("policy", policy!!) }, verify); edit = null }
    if (revoke != null) ConfirmDialog(Text.Revoke, Text.ConfirmHint, { revoke = null }) { vm.mutate("DELETE", "/v1/me/grants/${revoke!!.text("id")}"); revoke = null }
}
@Composable private fun NotificationSettings(vm: KeyalaViewModel, request: () -> Unit) {
    val enabled by vm.pushEnabled.collectAsStateWithLifecycle()
    val denied by vm.pushDenied.collectAsStateWithLifecycle()
    val context = LocalContext.current
    Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically) {
        androidx.compose.material3.Text(t(Text.Notifications), Modifier.weight(1f))
        Switch(enabled, enabled = !denied, onCheckedChange = { if (it) request() else vm.setNotifications(false) })
    }
    if (denied) TextButton(onClick = {
        context.startActivity(android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
            .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName))
    }) { androidx.compose.material3.Text(stringResource(R.string.enable_settings)) }
}

@Composable private fun Settings(vm: KeyalaViewModel, identity: Identity, verify: suspend () -> Boolean, notifications: () -> Unit, serverSettings: () -> Unit, onNested: (Boolean) -> Unit) {
    var providerConnections by remember { mutableStateOf(false) }
    DisposableEffect(providerConnections) { onNested(providerConnections); onDispose { onNested(false) } }
    if (providerConnections) {
        ProviderConnections(vm, verify) { providerConnections = false }
        return
    }
    val session by vm.session.collectAsStateWithLifecycle(); val me by vm.me.collectAsStateWithLifecycle(); val preferences by vm.preferences.collectAsStateWithLifecycle(); val passkeys by vm.passkeys.collectAsStateWithLifecycle()
    var deviceAuth by remember { mutableStateOf(vm.vault.requireDeviceAuth) }
    var confirm by remember { mutableStateOf<Text?>(null) }; var fresh by remember { mutableStateOf<String?>(null) }; var password by remember { mutableStateOf(false) }; var removePasskey by remember { mutableStateOf<String?>(null) }
    AppearanceRow()
    Receipt {
        Headline(t(Text.Account))
        Text(session?.user?.email.orEmpty())
        HorizontalDivider()
        TextButton(onClick = serverSettings) { Text(t(Text.Server) + "  " + vm.server.collectAsStateWithLifecycle().value) }
    }
    Destination(t(Text.ProviderConnections), R.drawable.ic_key) { providerConnections = true }
    Receipt { Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.SpaceBetween) { androidx.compose.material3.Text(t(Text.Route), Modifier.weight(1f)); Switch(checked = preferences.flag("openrouter_for_direct_apis"), onCheckedChange = { value -> vm.mutate("PATCH", "/v1/me/preferences", buildJsonObject { put("openrouter_for_direct_apis", value) }, verify) }) }; Hint(t(Text.RouteHint)); Hint(t(Text.NoKeyFallback)) }
    Headline(stringResource(R.string.access_settings))
    Receipt { Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.SpaceBetween) { androidx.compose.material3.Text(t(Text.DeviceAuth), Modifier.weight(1f)); Switch(deviceAuth, onCheckedChange = { value -> vm.action { if (identity.verifyDevice()) { vm.vault.requireDeviceAuth = value; deviceAuth = value } } }) }; Hint(stringResource(R.string.device_hint)); NotificationSettings(vm, notifications) }
    val methods by vm.methods.collectAsStateWithLifecycle()
    val origin by vm.server.collectAsStateWithLifecycle()
    val canRegister = supportedPasskeys(origin, methods)
    Receipt {
        Headline(t(Text.Passkeys))
        passkeys.forEach { key ->
            Row {
                Text(key.text("name"), Modifier.weight(1f))
                TextButton(onClick = { removePasskey = key.text("id") }) { Text(t(Text.Delete)) }
            }
        }
        when {
            methods.isEmpty() -> Hint(t(Text.Loading))
            !canRegister -> Hint(stringResource(R.string.no_passkeys_here))
            else -> {
                Hint(stringResource(R.string.passkey_steps))
                val busy by vm.busy.collectAsStateWithLifecycle()
                val context = LocalContext.current.applicationContext
                Action(Text.AddPasskey, !busy) {
                    vm.action {
                        checkPasskeyAssociation(context, origin)
                        fresh = "passkey"
                    }
                }
            }
        }
    }
    Receipt { Headline(t(Text.WebPassword)); Hint(t(Text.PasswordHint)); Action(if (me.flag("has_password")) Text.ResetPassword else Text.Save) { password = true }; if (me.flag("has_password")) Hint(t(Text.ResetHint)); if (me.flag("has_password")) TextButton(onClick = { confirm = Text.WebPassword }) { androidx.compose.material3.Text(t(Text.Delete)) } }
    Receipt { Action(Text.StopAll) { confirm = Text.StopAll }; Hint(t(Text.StopAllHint)); Action(Text.RevokeSessions) { confirm = Text.RevokeSessions }; Action(Text.Logout) { confirm = Text.Logout }; Action(Text.DeleteAccount) { fresh = "delete" } }
    ReportButton(vm)
    PrivacyDetails()
    if (password) PasswordDialog(onDismiss = { password = false }) { value -> vm.mutate("PUT", "/v1/me/password", json("password" to value), verify); password = false }
    if (fresh != null) FreshDialog(vm, identity, fresh == "delete", { fresh = null }) { proof ->
        if (fresh == "delete") vm.deleteAccount(proof) else vm.addPasskey(proof, identity::registerPasskey)
        fresh = null
    }
    if (removePasskey != null) ConfirmDialog(Text.Delete, Text.ConfirmHint, { removePasskey = null }) { vm.mutate("DELETE", "/v1/me/passkeys/${removePasskey!!}", verify = verify); removePasskey = null }
    if (confirm != null) ConfirmDialog(confirm!!, if (confirm == Text.StopAll) Text.StopAllHint else Text.ConfirmHint, { confirm = null }) {
        when(confirm) {
            Text.StopAll -> vm.mutate("POST", "/v1/me/stop-all", verify = verify)
            Text.RevokeSessions -> vm.mutate("POST", "/v1/me/sessions/revoke-all", buildJsonObject { put("keep_current", true) }, verify)
            Text.Logout -> vm.logout()
            Text.WebPassword -> vm.mutate("DELETE", "/v1/me/password", verify = verify)
            else -> Unit
        }; confirm = null
    }
}
@Composable private fun AgentIdentity(value: JsonObject) {
    Column(Modifier.semantics(mergeDescendants = true) {}) {
        androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.agent_local), style = MaterialTheme.typography.titleMedium)
        if (value.text("client_label").isNotBlank()) {
            androidx.compose.material3.Text(value.text("client_label"))
            Hint(androidx.compose.ui.res.stringResource(R.string.agent_self_reported))
        }
    }
}
@Composable private fun AgentDestination(vendor: String) {
    Hint(androidx.compose.ui.res.stringResource(R.string.agent_data_destination, providerTitle(vendor)))
}
@Composable private fun AgentConnectionEnd(grant: JsonObject) {
    val now by produceState(java.time.Instant.now(), grant) {
        while (true) { value = java.time.Instant.now(); kotlinx.coroutines.delay(60_000) }
    }
    val minutes = grant.agentEndMinutes(now)
    val hours = grant.agentEndHours(now)
    Hint(when {
        minutes == null -> androidx.compose.ui.res.stringResource(R.string.agent_ends_at, grant.obj("policy").text("expires_at"))
        minutes <= 0 -> androidx.compose.ui.res.stringResource(R.string.agent_ended)
        hours != null && hours >= 1 -> androidx.compose.ui.res.stringResource(R.string.agent_ends_hours, hours)
        else -> androidx.compose.ui.res.stringResource(R.string.agent_ends_minutes, minutes)
    })
}
@Composable private fun AgentGrantManager(vm: KeyalaViewModel, agents: List<JsonObject>, verify: suspend () -> Boolean) {
    var selectedId by remember { mutableStateOf<String?>(null) }
    var revision by remember { mutableIntStateOf(0) }
    var access by remember { mutableStateOf(false) }
    var confirm by remember { mutableStateOf(false) }
    var copied by remember { mutableStateOf(false) }
    val busy by vm.busy.collectAsStateWithLifecycle()
    val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
    val now by produceState(java.time.Instant.now()) { while (true) { value = java.time.Instant.now(); kotlinx.coroutines.delay(1_000) } }
    val selected = agents.firstOrNull { it.text("id") == selectedId }
    agents.forEach { grant -> AgentGrantRow(grant, now, onClick = { selectedId = grant.text("id"); revision++ }, onPairAgain = { selectedId = grant.text("id"); revision++ }) }
    selected?.let { grant ->
        val id = grant.text("id")
        val rev = revision
        AgentGrantDetailDialog(grant, now, busy, copied,
            onDismiss = { selectedId = null; access = false },
            onAccess = { access = true },
            onDisconnect = { confirm = true },
            onRemove = { confirm = true },
            onCopyCommand = {
                agentPairCommand(grant.text("vendor"))?.let { clipboard.setText(androidx.compose.ui.text.AnnotatedString(it)); copied = true }
            })
        if (access && !confirm) AgentAccessSheet(
            initial = grant.obj("policy"), isRequest = false, futureCallsLabel = true, busy = busy,
            expiresAt = grant.obj("policy").text("expires_at"), onDismiss = { access = false },
            onConfirm = { policy ->
                if (policy != null) vm.updateAgentPolicy(id, policy, verify, stillSelected = { selectedId == id && revision == rev }, done = { access = false })
            })
        if (confirm) ConfirmDialog(Text.Revoke, Text.ConfirmHint,
            { confirm = false }) {
                vm.mutate("DELETE", "/v1/me/grants/$id")
                confirm = false; selectedId = null
            }
    }
}
@Composable private fun reviewCountdown(vm: KeyalaViewModel, request: JsonObject, revision: Int): Int {
    val approved by vm.approvedHere.collectAsStateWithLifecycle()
    val owner = LocalLifecycleOwner.current
    val manager = LocalContext.current.getSystemService(android.view.accessibility.AccessibilityManager::class.java)
    var seconds by remember { mutableIntStateOf(0) }
    val terminal = request.text("status") in setOf("completed", "failed")
    LaunchedEffect(revision) { vm.markOpened(request.text("id")) }
    LaunchedEffect(approved, terminal, owner) {
        seconds = 0
        if (!approved || !terminal) return@LaunchedEffect
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            try {
                for (second in 15 downTo 1) {
                    if (manager.isTouchExplorationEnabled) {
                        vm.approvedHere.value = false
                        return@repeatOnLifecycle
                    }
                    seconds = second
                    kotlinx.coroutines.delay(1000)
                }
                if (revision == vm.requestRevision && !manager.isTouchExplorationEnabled) vm.returnToInbox(true)
            } finally { seconds = 0 }
        }
    }
    return if (approved && terminal) seconds else 0
}

private fun Modifier.observeReview(seconds: Int, stay: () -> Unit): Modifier =
    if (seconds == 0) this else pointerInput(Unit) {
        awaitPointerEventScope {
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                if (event.changes.any { it.pressed } || event.type == androidx.compose.ui.input.pointer.PointerEventType.Scroll) stay()
            }
        }
    }

@Composable private fun ReturnBar(seconds: Int, stay: () -> Unit) {
    if (seconds > 0) Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        androidx.compose.material3.Text(stringResource(R.string.activity_countdown, seconds), Modifier.weight(1f), style = MaterialTheme.typography.bodySmall)
        TextButton(onClick = stay) { androidx.compose.material3.Text(stringResource(R.string.stay_here)) }
    }
}

@Composable private fun RequestDialog(vm: KeyalaViewModel, request: JsonObject, revision: Int, verify: suspend () -> Boolean) {
    val ready by vm.connected.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val seconds = reviewCountdown(vm, request, revision)
    val stay = { vm.approvedHere.value = false }
    if (request.isAgentRequest()) {
        AgentRequestReview(vm, request, revision, verify, ready, busy, seconds, stay)
        return
    }
    var approve by remember { mutableStateOf(false) }
    ReviewDialog(request.obj("app").text("name"), vm::closeRequest, seconds, stay) {
        Field(Text.Status, statusText(request.text("status"))); Field(Text.Vendor, providerTitle(request.text("vendor"))); Field(Text.Billing, providerTitle(request.text("billing_vendor").ifBlank { request.text("vendor") })); Field(Text.Model, request.text("model"))
        request.obj("key").takeIf { it.isNotEmpty() }?.let { key ->
            Field(Text.ApiKey, keyLabel(key) + if (key.flag("removed")) " • ${t(Text.KeyRemoved)}" else "")
        }
        request.text("key_version").takeIf(String::isNotBlank)?.let { Field(Text.KeyVersion, it) }
        request.text("input_tokens").takeIf(String::isNotBlank)?.let { Field(Text.InputTokens, it) }
        request.text("output_tokens").takeIf(String::isNotBlank)?.let { Field(Text.OutputTokens, it) }
        request.text("upstream_model").takeIf { it.isNotEmpty() }?.let { Field(Text.RouteSummary, it) }
        Field(Text.Estimate, money(request["estimated_usd"])); Field(Text.Actual, money(request["actual_usd"]))
        (request["coupon"] as? JsonObject)?.let { CouponCreditCard(it) }
        RecordNotes(request)
        if (request.text("status") != "pending") ReportButton(vm, request, stay)
        if (request.flag("purged")) Hint(t(Text.Purged)) else {
            Headline(t(Text.Payload)); JsonContent(request["payload"])
            Headline(t(Text.Response)); JsonContent(request["response"])
        }
        if (request.text("status") == "pending") { Action(Text.Allow, ready && !busy && (request["coupon"] !is JsonObject || request.obj("coupon").text("status") == "active")) { approve = true }; Action(Text.Deny, ready && !busy) { vm.requestDecision(request.text("id"), revision, false, null, verify) } }
    }
    if (approve) PolicyDialog(Text.Allow, request["coupon"] !is JsonObject, true, { approve = false }, allowsTrust = request.requestAllowsTrust()) { policy -> vm.requestDecision(request.text("id"), revision, true, policy, verify); approve = false }
}
@Composable private fun AgentRequestReview(vm: KeyalaViewModel, request: JsonObject, revision: Int, verify: suspend () -> Boolean, ready: Boolean, busy: Boolean, seconds: Int, stay: () -> Unit) {
    var access by remember { mutableStateOf(false) }
    var expanded by remember(request) { mutableStateOf(true) }
    var selectedPolicy by remember(request) { mutableStateOf<JsonObject?>(null) }
    val grants by vm.grants.collectAsStateWithLifecycle()
    val status = request.text("status")
    val pending = status == "pending"
    val agentGrant = if (request.isAgentRequest()) grants.firstOrNull { it.text("id") == request.text("grant_id") } else null
    val now by produceState(java.time.Instant.now(), agentGrant) { while (true) { value = java.time.Instant.now(); kotlinx.coroutines.delay(1_000) } }
    val agentGrantExpiresAt = agentGrant?.obj("policy")?.text("expires_at")
    val agentGrantActiveNow = !request.isAgentRequest() || agentGrant?.let { agentGrantActive(it, now) } == true
    val hasActualCost = request["actual_usd"] != null && request["actual_usd"] != JsonNull
    val hasPayload = request.agentRequestHasPayload()
    val costLabel = androidx.compose.ui.res.stringResource(if (hasActualCost && status != "uncertain") R.string.agent_reported_cost else R.string.agent_estimated_cost)
    val amount = if (status == "uncertain") androidx.compose.ui.res.stringResource(R.string.agent_uncertain_cost, money(request["estimated_usd"])) else money(actualOrEstimatedCost(request["actual_usd"], request["estimated_usd"]))
    val selectedScope = when (selectedPolicy?.text("mode")) {
        "count" -> androidx.compose.ui.res.stringResource(R.string.agent_next_calls_value, selectedPolicy?.text("remaining_count")?.toIntOrNull() ?: 1)
        "budget" -> "$" + (selectedPolicy?.text("remaining_usd") ?: "0")
        else -> androidx.compose.ui.res.stringResource(R.string.agent_scope_this_call)
    }
    val scopeDescription = androidx.compose.ui.res.stringResource(R.string.agent_access_scope_description, androidx.compose.ui.res.stringResource(R.string.agent_allow_scope_label), selectedScope)
    androidx.compose.ui.window.Dialog(onDismissRequest = vm::closeRequest, properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxWidth().fillMaxHeight(0.94f).padding(12.dp), shape = RoundedCornerShape(20.dp), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.fillMaxSize().observeReview(seconds, stay)) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.agent_review_request), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                    TextButton(onClick = vm::closeRequest, modifier = Modifier.heightIn(min = 48.dp)) { androidx.compose.material3.Text(t(Text.Close)) }
                }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    AgentIdentityHeader(request)
                    if (status != "pending") ReportButton(vm, request, stay)
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                        AgentProviderMark(request.text("vendor"), 24.dp)
                        Spacer(Modifier.width(8.dp))
                        androidx.compose.material3.Text(providerTitle(request.text("vendor")) + "   " + request.text("model"), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, maxLines = 2)
                    }
                    Surface(shape = RoundedCornerShape(999.dp), color = MaterialTheme.colorScheme.secondaryContainer, contentColor = MaterialTheme.colorScheme.onSecondaryContainer) {
                        androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(agentTerminalStatus(status)), Modifier.padding(horizontal = 14.dp, vertical = 6.dp), style = MaterialTheme.typography.labelLarge)
                    }
                    androidx.compose.material3.Text(amount, style = MaterialTheme.typography.headlineLarge, fontFamily = FontFamily.Serif, fontWeight = FontWeight.SemiBold)
                    androidx.compose.material3.Text(costLabel, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    RecordNotes(request)
                    if (status == "uncertain") androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.agent_uncertain_copy), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
                    request.obj("key").takeIf { status != "pending" && it.isNotEmpty() }?.let { key ->
                        AgentKeyValue(
                            t(Text.ApiKey),
                            keyLabel(key) + if (key.flag("removed")) " • ${t(Text.KeyRemoved)}" else "",
                            lock = true,
                        )
                    }
                    AgentKeyValue(androidx.compose.ui.res.stringResource(R.string.agent_payload_characters), requestCharacterCount(request["payload"]).toString())
                    if (!hasPayload) androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.agent_payload_unavailable))
                    else {
                        TextButton(onClick = { expanded = !expanded }, modifier = Modifier.heightIn(min = 48.dp)) { androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(if (expanded) R.string.agent_hide_payload else R.string.agent_show_payload)) }
                        if (expanded) JsonContent(request["payload"])
                    }
                    if (!pending && !request.flag("purged") && request["response"] != null && request["response"] != JsonNull) {
                        Headline(t(Text.Response))
                        JsonContent(request["response"])
                    }
                    if (pending) Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(enabled = hasPayload && agentGrantActiveNow && !busy, role = Role.Button, onClick = { access = true }).semantics(mergeDescendants = true) {
                            contentDescription = scopeDescription
                        }, horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically,
                    ) {
                        androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.agent_allow_scope_label), style = MaterialTheme.typography.titleSmall)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            androidx.compose.material3.Text(selectedScope)
                            androidx.compose.material3.Text("⌄", color = MaterialTheme.colorScheme.primary)
                        }
                    }
                }
                ReturnBar(seconds, stay)
                if (pending) Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedButton(onClick = { vm.requestDecision(request.text("id"), revision, false, null, verify) }, enabled = ready && !busy, modifier = Modifier.weight(1f).heightIn(min = 48.dp)) { androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.agent_deny_action)) }
                    Button(onClick = { vm.requestDecision(request.text("id"), revision, true, selectedPolicy, verify) }, enabled = ready && !busy && hasPayload && agentGrantActiveNow, modifier = Modifier.weight(1f).heightIn(min = 48.dp)) { androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.agent_allow_action)) }
                }
            }
        }
    }
    if (access && pending) AgentAccessSheet(initial = selectedPolicy ?: buildJsonObject { put("mode", "ask") }, isRequest = true, busy = busy,
        title = androidx.compose.ui.res.stringResource(R.string.agent_access_title),
        submitLabel = androidx.compose.ui.res.stringResource(R.string.agent_use_access), expiresAt = agentGrantExpiresAt, minimumBudget = request["estimated_usd"]?.let { runCatching { it.jsonPrimitive.content }.getOrNull() } ?: "0", onDismiss = { access = false },
        onConfirm = { policy -> selectedPolicy = policy; access = false })
}
@Composable private fun LinkDialog(vm: KeyalaViewModel, link: ReviewLink, preview: JsonObject, revision: Int, verify: suspend () -> Boolean, onAddKey: () -> Unit) {
    if (preview.isAgent() && link.kind == "connect") {
        AgentLinkReview(vm, link, preview, revision, verify, onAddKey)
        return
    }
    var approve by remember(revision, preview) { mutableStateOf(false) }
    val ready by vm.connected.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val keys = preview["keys"]?.objects().orEmpty()
    val alternatives = preview.alternativeKeys()
    var ownKey by remember(revision, preview) { mutableStateOf(false) }
    val sponsored = preview["coupon"] is JsonObject && !ownKey
    val approvalBilling = when {
        preview.isAgent() -> preview.text("vendor")
        ownKey -> preview.text("key_billing_vendor").ifBlank { preview.billingVendor() }
        else -> preview.billingVendor()
    }
    var chooseKey by remember(revision, preview) { mutableStateOf(false) }
    var approvalKey by remember(revision, preview) { mutableStateOf<String?>(null) }
    ReviewDialog(if (preview.isAgent()) androidx.compose.ui.res.stringResource(R.string.agent_local) else if (link.kind == "login") t(Text.WebLogin) else preview.obj("app").text("name").ifBlank { t(Text.Review) }, vm::closeLink) {
        ServerLabel(vm); Hint(t(Text.Phishing)); Field(Text.Expires, preview.text("expires_at"))
        when(link.kind) {
            "connect" -> {
                Field(Text.Vendor, providerTitle(preview.text("vendor"))); Field(Text.Billing, providerTitle(approvalBilling))
                if (preview.isAgent()) {
                    AgentIdentity(preview)
                    Hint(androidx.compose.ui.res.stringResource(R.string.agent_explanation))
                    AgentDestination(preview.text("vendor"))
                    Hint(androidx.compose.ui.res.stringResource(R.string.agent_lifetime))
                } else {
                    val origin = preview.text("origin")
                    if (origin.isBlank()) Hint(t(Text.Unverified)) else Field(Text.Origin, origin)
                }
                if (alternatives.isNotEmpty()) {
                    Choice(androidx.compose.ui.res.stringResource(R.string.connect_coupon), !ownKey) { ownKey = false }
                    Choice(androidx.compose.ui.res.stringResource(R.string.connect_own_key), ownKey) { ownKey = true }
                }
                if (sponsored) {
                    androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.coupon_phone_approval))
                    androidx.compose.material3.Text(androidx.compose.ui.res.stringResource(R.string.coupon_stops_when_done))
                }
                if (preview.flag("requires_ask")) Hint(t(Text.FirstGrant))
                Button(onClick = {
                    if (sponsored) {
                        approvalKey = null
                        approve = true
                    } else chooseKey = true
                }, enabled = ready && !busy, modifier = Modifier.fillMaxWidth()) {
                    androidx.compose.material3.Text(if (preview.isAgent()) androidx.compose.ui.res.stringResource(R.string.agent_connect) else t(Text.Allow))
                }; Action(Text.Deny, ready && !busy) { vm.decideLink(link, revision, "deny", policy("ask", ""), verify) }
            }
            "enroll" -> {
                Field(Text.Vendor, providerTitle(preview.text("vendor"))); Field(Text.Status, statusText(preview.text("status"))); Field(Text.CandidateKey, preview.text("last4").ifBlank { "—" }); Hint(t(Text.EnrollmentHint))
                when(preview.text("status")) {
                    "pending" -> Action(Text.Claim, ready && !busy) { vm.decideLink(link, revision, "claim", policy("ask", ""), verify) }
                    "submitted" -> Action(Text.ConfirmKey, ready && !busy) { vm.decideLink(link, revision, "confirm", policy("ask", ""), verify) }
                }
                if (preview.text("status") in listOf("claimed", "submitted")) Action(Text.Cancel) { vm.decideLink(link, revision, "cancel", policy("ask", ""), verify) }
            }
            "login" -> {
                Field(Text.Browser, preview.text("user_agent")); Field(Text.Country, preview.text("country")); Field(Text.Status, statusText(preview.text("status"))); Hint(t(Text.WebLoginHint))
                if (preview.text("status") == "pending") { Action(Text.Allow, ready && !busy) { vm.decideLink(link, revision, "approve", policy("ask", ""), verify) }; Action(Text.Deny, ready && !busy) { vm.decideLink(link, revision, "deny", policy("ask", ""), verify) } }
            }
        }
    }
    if (chooseKey) KeyPicker(if (ownKey) alternatives else keys, approvalBilling, "", { chooseKey = false }) { id ->
        approvalKey = id
        chooseKey = false
        if (preview.isAgent()) vm.decideLink(link, revision, "approve", policy("ask", ""), verify, approvalBilling, id)
        else approve = true
    }
    if (approve) PolicyDialog(Text.Allow, !sponsored && !preview.isAgent() && !preview.flag("requires_ask"), false, { approve = false }) { selected -> vm.decideLink(link, revision, "approve", selected!!, verify, approvalBilling, approvalKey); approve = false }
}
@Composable private fun AgentLinkReview(vm: KeyalaViewModel, link: ReviewLink, preview: JsonObject, revision: Int, verify: suspend () -> Boolean, onAddKey: () -> Unit) {
    val ready by vm.connected.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val allKeys by vm.keys.collectAsStateWithLifecycle()
    val keys = eligibleKeys(allKeys, preview.text("vendor"))
    var selectedId by remember(preview) { mutableStateOf(keys.singleOrNull()?.text("id")) }
    var choose by remember { mutableStateOf(false) }
    AgentConnectReviewDialog(
        preview = preview,
        selectedKey = keys.firstOrNull { it.text("id") == selectedId },
        keyCount = keys.size,
        busy = busy,
        ready = ready,
        onChooseKey = { choose = true },
        onAddKey = onAddKey,
        onConnect = { vm.decideLink(link, revision, "approve", policy("ask", ""), verify, preview.text("vendor"), selectedId) },
        onDeny = { vm.decideLink(link, revision, "deny", policy("ask", ""), verify) },
        onDismiss = vm::closeLink,
    )
    if (choose) KeyPicker(keys, preview.text("vendor"), selectedId.orEmpty(), { choose = false }) { id -> selectedId = id; choose = false }
}
@Composable private fun JsonContent(value: JsonElement?) { SelectionContainer { androidx.compose.material3.Text(value?.let { wireJson.encodeToString(JsonElement.serializer(), it) } ?: "—", fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall) } }
@Composable internal fun ReviewDialog(title: String, dismiss: () -> Unit, seconds: Int = 0, stay: () -> Unit = {}, content: @Composable ColumnScope.() -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = dismiss, properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxWidth().fillMaxHeight(0.94f).padding(12.dp), shape = RoundedCornerShape(20.dp)) {
            Column(Modifier.padding(20.dp).observeReview(seconds, stay)) {
                Row { androidx.compose.material3.Text(title, Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall, fontFamily = FontFamily.Serif); TextButton(onClick = dismiss) { androidx.compose.material3.Text(t(Text.Close)) } }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp), content = content)
                ReturnBar(seconds, stay)
            }
        }
    }
}
@Composable private fun InputDialog(title: Text, label: Text, initial: String, hint: Text?, secret: Boolean = false, onDismiss: () -> Unit, save: (String) -> Unit) {
    var value by remember { mutableStateOf(initial) }
    AlertDialog(onDismissRequest = onDismiss, title = { androidx.compose.material3.Text(t(title)) }, text = { Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { if (hint != null) Hint(t(hint)); if (secret) OutlinedTextField(value, { value = it }, label = { androidx.compose.material3.Text(t(label)) }, visualTransformation = PasswordVisualTransformation(), singleLine = true, modifier = Modifier.fillMaxWidth()) else OutlinedTextField(value, { value = it }, label = { androidx.compose.material3.Text(t(label)) }, singleLine = true, modifier = Modifier.fillMaxWidth()) } }, confirmButton = { TextButton(onClick = { save(value) }, enabled = value.isNotBlank()) { androidx.compose.material3.Text(t(Text.Save)) } }, dismissButton = { TextButton(onClick = onDismiss) { androidx.compose.material3.Text(t(Text.Cancel)) } })
}
/** Says what is wrong while typing; length counts code points like the server, any character is allowed. */
@Composable private fun PasswordDialog(onDismiss: () -> Unit, save: (String) -> Unit) {
    var value by remember { mutableStateOf("") }; var again by remember { mutableStateOf("") }
    val count = value.codePointCount(0, value.length)
    val problem = when { value.isEmpty() -> null; count < 8 -> Text.PasswordShort; count > 200 -> Text.PasswordLong; again.isNotEmpty() && again != value -> Text.PasswordMismatch; else -> null }
    val field = @Composable { text: String, change: (String) -> Unit, label: Text -> OutlinedTextField(text, change, label = { androidx.compose.material3.Text(t(label)) }, visualTransformation = PasswordVisualTransformation(), singleLine = true, isError = problem != null, modifier = Modifier.fillMaxWidth()) }
    AlertDialog(onDismissRequest = onDismiss, title = { androidx.compose.material3.Text(t(Text.WebPassword)) }, text = { Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Hint(t(Text.PasswordHint)); field(value, { value = it }, Text.Password); field(again, { again = it }, Text.PasswordConfirm)
        if (problem != null) androidx.compose.material3.Text(t(problem), color = androidx.compose.material3.MaterialTheme.colorScheme.error)
    } }, confirmButton = { TextButton(onClick = { save(value) }, enabled = problem == null && value.isNotEmpty() && again == value) { androidx.compose.material3.Text(t(Text.Save)) } }, dismissButton = { TextButton(onClick = onDismiss) { androidx.compose.material3.Text(t(Text.Cancel)) } })
}
@Composable internal fun ConfirmDialog(title: Text, hint: Text, dismiss: () -> Unit, confirm: () -> Unit) { AlertDialog(onDismissRequest = dismiss, title = { androidx.compose.material3.Text(t(title)) }, text = { Hint(t(hint)) }, confirmButton = { TextButton(onClick = confirm) { androidx.compose.material3.Text(t(Text.Confirm)) } }, dismissButton = { TextButton(onClick = dismiss) { androidx.compose.material3.Text(t(Text.Cancel)) } }) }
@Composable private fun PolicyDialog(title: Text, wide: Boolean, once: Boolean, dismiss: () -> Unit, allowsTrust: Boolean = true, confirm: (JsonObject?) -> Unit) {
    var mode by remember { mutableStateOf(if (once) "once" else "ask") }; var amount by remember { mutableStateOf("") }; var invalid by remember { mutableStateOf(false) }
    AlertDialog(onDismissRequest = dismiss, title = { androidx.compose.material3.Text(t(title)) }, text = { Column(Modifier.verticalScroll(rememberScrollState())) {
        val choices = if (once) listOf("once" to Text.Once) else listOf("ask" to Text.Ask)
        (choices + (if (wide) listOf("count" to Text.Count, "budget" to Text.Budget) else emptyList()) + (if (wide && allowsTrust) listOf("trust" to Text.Trust) else emptyList())).forEach { (value, label) -> Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = mode == value, role = Role.RadioButton, onClick = { mode = value }), horizontalArrangement = Arrangement.spacedBy(8.dp)) { RadioButton(mode == value, null); androidx.compose.material3.Text(t(label), Modifier.padding(top = 12.dp)) } }
        if (mode !in listOf("once", "ask")) OutlinedTextField(amount, { amount = it }, label = { androidx.compose.material3.Text(t(Text.Amount)) }, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal), isError = invalid)
        if (mode == "count" && once) Hint(androidx.compose.ui.res.stringResource(R.string.agent_count_includes_current))
        if (mode == "trust") Hint(t(Text.TrustHint)); if (invalid) Hint(t(Text.InvalidAmount))
    } }, confirmButton = { TextButton(onClick = { val result = runCatching { if (mode == "once") null else { require(mode != "trust" || allowsTrust); policy(mode, amount) } }; if (result.isSuccess) confirm(result.getOrNull()) else invalid = true }) { androidx.compose.material3.Text(t(Text.Allow)) } }, dismissButton = { TextButton(onClick = dismiss) { androidx.compose.material3.Text(t(Text.Cancel)) } })
}
@Composable private fun PasswordLogin(vm: KeyalaViewModel, dismiss: () -> Unit) {
    var username by remember { mutableStateOf("") }; var password by remember { mutableStateOf("") }
    AlertDialog(onDismissRequest = dismiss, title = { androidx.compose.material3.Text(t(Text.OperatorLogin)) }, text = { Column { OutlinedTextField(username, { username = it }, label = { androidx.compose.material3.Text(t(Text.Username)) }, singleLine = true); OutlinedTextField(password, { password = it }, label = { androidx.compose.material3.Text(t(Text.Password)) }, visualTransformation = PasswordVisualTransformation(), singleLine = true) } }, confirmButton = { TextButton(onClick = { val user = username; val secret = password; password = ""; vm.signIn("password") { json("username" to user, "password" to secret) }; dismiss() }, enabled = username.isNotBlank() && password.isNotEmpty()) { androidx.compose.material3.Text(t(Text.SignIn)) } }, dismissButton = { TextButton(onClick = dismiss) { androidx.compose.material3.Text(t(Text.Cancel)) } })
}
@Composable private fun FreshDialog(vm: KeyalaViewModel, identity: Identity, delete: Boolean, dismiss: () -> Unit, submit: (suspend (ApiClient) -> JsonObject) -> Unit) {
    val me by vm.me.collectAsStateWithLifecycle(); val session by vm.session.collectAsStateWithLifecycle()
    var password by remember { mutableStateOf("") }; var confirmation by remember { mutableStateOf("") }
    val methods by vm.methods.collectAsStateWithLifecycle()
    val server by vm.server.collectAsStateWithLifecycle()
    val canUsePasskey = me.flag("has_passkey") && supportedPasskeys(server, methods)
    val enabled = !delete || confirmation == "DELETE"
    AlertDialog(onDismissRequest = dismiss, title = { androidx.compose.material3.Text(t(if (delete) Text.DeleteAccount else Text.FreshIdentity)) }, text = { Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (delete) Hint(t(Text.DeleteHint)) else Hint(stringResource(R.string.passkey_steps))
        if (delete) OutlinedTextField(confirmation, { confirmation = it }, label = { androidx.compose.material3.Text(t(Text.ConfirmDelete)) }, singleLine = true)
        if (canUsePasskey) Action(Text.Passkey, enabled) { submit { api -> buildJsonObject { put("passkey", identity.passkey(api.call("POST", "/v1/auth/passkey/options").jsonObject)) } } }
        when(session?.user?.auth_provider) {
            "google" -> if (methods.flag("google") && BuildConfig.GOOGLE_WEB_CLIENT_ID.isNotBlank()) {
                Action(Text.Google, enabled) { submit { json("id_token" to identity.google()) } }
            } else if (!canUsePasskey) Hint(stringResource(R.string.no_account_proof))
            "password" -> { Hint(stringResource(R.string.proof_password)); OutlinedTextField(password, { password = it }, visualTransformation = PasswordVisualTransformation(), label = { androidx.compose.material3.Text(stringResource(R.string.login_password)) }); Action(Text.Confirm, enabled && password.isNotEmpty()) { val secret = password; password = ""; submit { json("password" to secret) } } }
            "dev" -> Action(Text.Confirm, enabled) { submit { json("email" to session!!.user.email) } }
            else -> if (!canUsePasskey) Hint(stringResource(R.string.no_account_proof))
        }
    } }, confirmButton = {}, dismissButton = { TextButton(onClick = dismiss) { androidx.compose.material3.Text(t(Text.Cancel)) } })
}

@Composable private fun policyDescription(value: JsonObject): String = when(value.text("mode")) {
    "count" -> "${t(Text.Count)}: ${value.text("remaining_count")}"
    "budget" -> "${t(Text.Budget)}: ${money(value["remaining_usd"])}"
    "trust" -> "${t(Text.Trust)}: ${money(value["alert_usd_per_day"])}"
    else -> t(Text.Ask)
}
@Composable internal fun statusText(status: String): String = androidx.compose.ui.res.stringResource(when(status) {
    "active" -> R.string.wallet_key_active
    "valid" -> R.string.wallet_key_valid
    "invalid" -> R.string.wallet_key_invalid
    "unverified" -> R.string.wallet_key_unverified
    "unreachable" -> R.string.wallet_key_unreachable
    "unknown", "" -> R.string.wallet_unknown_cost
    "pending" -> R.string.status_pending
    "approved" -> R.string.status_approved
    "sending" -> R.string.status_sending
    "denied" -> R.string.status_denied
    "expired" -> R.string.status_expired
    "completed" -> R.string.status_completed
    "failed" -> R.string.status_failed
    "uncertain" -> R.string.status_uncertain
    "claimed" -> R.string.status_claimed
    "submitted" -> R.string.status_submitted
    "saved" -> R.string.status_saved
    "cancelled" -> R.string.status_cancelled
    "exchanging" -> R.string.status_exchanging
    "used" -> R.string.status_used
    else -> R.string.error_generic
})
