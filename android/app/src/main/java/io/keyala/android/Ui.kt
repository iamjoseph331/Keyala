@file:OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
package io.keyala.android

import androidx.compose.foundation.*
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.onSizeChanged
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
    val session by vm.session.collectAsStateWithLifecycle()
    val activity = androidx.activity.compose.LocalActivity.current
    val view = androidx.compose.ui.platform.LocalView.current
    SideEffect {
        activity?.let {
            androidx.core.view.WindowCompat.getInsetsController(it.window, view).apply {
                isAppearanceLightStatusBars = !dark || session == null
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
        var past by rememberSaveable { mutableStateOf(false) }
        var navHeight by remember { mutableIntStateOf(0) }
        var walletAction by remember { mutableStateOf<WalletAction?>(null) }
        val scroll = rememberScrollState()
        var nested by remember { mutableStateOf(false) }
        var tab by rememberSaveable { mutableIntStateOf(0) }
        val alertGrant by vm.alertGrant.collectAsStateWithLifecycle()
        LaunchedEffect(alertGrant) { if (alertGrant != null) tab = 1 }
        val shift = remember(tab, nested) { androidx.compose.animation.core.Animatable(0f) }
        val entrance = remember { androidx.compose.animation.core.Animatable(1f) }
        LaunchedEffect(tab) {
            entrance.snapTo(0f)
            entrance.animateTo(1f, androidx.compose.animation.core.spring(dampingRatio = .8f))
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
        val titles = listOf(stringResource(R.string.inbox_title), t(Text.Apps), stringResource(R.string.shell_keys), t(Text.Settings))
        val icons = listOf(R.drawable.ic_inbox, R.drawable.ic_tabs, R.drawable.ic_key, R.drawable.ic_gear)
        var agentConnectDialog by remember { mutableStateOf(false) }
        var agentConnectCode by remember { mutableStateOf("") }
        var deferredRevision by rememberSaveable { mutableStateOf<Int?>(null) }
        val deferLinkForKey = deferredRevision == vm.linkRevision && link?.kind == "connect"
        val resumeConnection = {
            if (deferredRevision == vm.linkRevision) vm.reloadConnection()
            deferredRevision = null
        }
        var passwordLogin by remember { mutableStateOf(false) }
        val snackbarState = remember { SnackbarHostState() }
        val connectedName = connectedAgent.orEmpty().ifBlank { androidx.compose.ui.res.stringResource(R.string.agent_badge) }
        val connectedToast = androidx.compose.ui.res.stringResource(R.string.agent_connected_toast, connectedName)
        LaunchedEffect(tab) { scroll.scrollTo(0); if (tab != 2 && deferLinkForKey) resumeConnection() }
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
        val showFab = session != null && tab != 3 && !nested
        Scaffold(
            // The welcome illustration draws to the edges. Signed-in bars and actions
            // share the same horizontal safe area, including a landscape cutout.
            modifier = if (session == null) Modifier else Modifier.windowInsetsPadding(
                WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
            ),
            contentWindowInsets = if (session == null) WindowInsets(0) else ScaffoldDefaults.contentWindowInsets,
            snackbarHost = { SnackbarHost(snackbarState, Modifier.safeDrawingPadding()) },
            floatingActionButton = {
                if (showFab) ShellActions(tab, navHeight, scan, { codeDialog = true },
                    { vm.coupons.openList() }, { walletAction = it })
            },
            topBar = {
                if (session != null && !nested) PageTitle(titles[tab]) {
                    if (tab == 2) IconButton(onClick = { walletAction = WalletAction.Manage }) {
                        HomeIcon(R.drawable.ic_tune, stringResource(R.string.flow_sort))
                    } else IconButton(onClick = vm::refreshFromToolbar) { HomeIcon(R.drawable.ic_refresh, t(Text.Refresh)) }
                    if (tab == 1) StopAccessButton(!busy) {
                        vm.mutate("POST", "/v1/me/stop-all", verify = verify)
                    }
                }
            },
            bottomBar = {
                if (session != null && !nested) NavigationBar(modifier = Modifier.onSizeChanged { navHeight = it.height }, containerColor = colors.surfaceVariant, tonalElevation = 0.dp) {
                    titles.forEachIndexed { index, label ->
                        NavigationBarItem(selected = tab == index, onClick = { tab = index },
                            colors = NavigationBarItemDefaults.colors(selectedIconColor = colors.primary, selectedTextColor = colors.primary),
                            icon = {
                                val zoom by androidx.compose.animation.core.animateFloatAsState(if (index == tab) 1.08f else 1f,
                                    androidx.compose.animation.core.spring(dampingRatio = .8f), label = "tab")
                                BadgedBox(modifier = Modifier.graphicsLayer { scaleX = zoom; scaleY = zoom },
                                    badge = { if (index == 0) UnreadBadge(unread) }) { HomeIcon(icons[index]) }
                            },
                            label = { Text(label) })
                    }
                }
            },
        ) { padding ->
            if (session == null) {
                Welcome(vm, identity, link != null || couponState.code != null || pendingAgentConnect != null,
                    snackbarState, scan, { codeDialog = true }, { serverDialog = true }, { passwordLogin = true })
            } else Column(Modifier.padding(padding).consumeWindowInsets(padding).imePadding().fillMaxSize()) {
                if (busy) {
                    if (android.animation.ValueAnimator.areAnimatorsEnabled()) LinearProgressIndicator(Modifier.fillMaxWidth())
                    else Text(t(Text.Loading), Modifier.padding(horizontal = 16.dp))
                }
                val paging = session != null && !busy && !nested && !deferLinkForKey
                Column(Modifier.fillMaxSize().graphicsLayer {
                    alpha = 0.6f + 0.4f * entrance.value
                    translationX = size.width * shift.value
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
                }.verticalScroll(scroll).padding(horizontal = 16.dp, vertical = 10.dp)
                    .padding(bottom = if (showFab) 80.dp else 0.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (deferLinkForKey && tab == 2 && !nested) {
                        Button(onClick = resumeConnection, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
                            Text(stringResource(R.string.resume_connection))
                        }
                    }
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
                    CompositionLocalProvider(LocalDepth provides shift) { when (tab) {
                        0 -> RequestList(vm, past, unread, { walletAction = WalletAction.Add; tab = 2 }) { past = it; vm.recentActivity.value = null }
                        1 -> GrantList(vm, verify, scroll) { nested = it }
                        2 -> WalletScreen(vm, verify, open, scan, scroll, snackbarState, walletAction, { walletAction = null }, resumeConnection) { nested = it }
                        3 -> Settings(vm, identity, verify, notifications, { serverDialog = true }, scroll) { nested = it }
                    } }
                }
            }
        }
        ScannerHost(scanning, { scanning = false }, { scanning = false; codeDialog = true }, vm::receive)
        if (couponState.visible) CouponScreens(vm)
        if (serverDialog) InputDialog(Text.Server, Text.Server, server, Text.ServerHint, onDismiss = { serverDialog = false }) { vm.changeServer(it); serverDialog = false }
        if (codeDialog || agentConnectDialog) {
            val closeCode = {
                codeDialog = false
                agentConnectDialog = false
                vm.clearPendingAgentConnectCode()
            }
            CodeSheet(if (agentConnectDialog) agentConnectCode else "", server, closeCode) { value ->
                closeCode()
                val code = pairingCode(value) ?: reviewLink(value, server)?.takeIf { it.kind == "connect" }?.id
                if (code != null) vm.reviewConnectCode(code) else vm.receive(value)
            }
        }
        if (passwordLogin) PasswordLogin(vm) { passwordLogin = false }
        val reviewState = androidx.compose.runtime.saveable.rememberSaveableStateHolder()
        if (detail != null && session != null) {
            val item = detail!!
            reviewState.SaveableStateProvider(item.text("id")) {
                RequestDialog(vm, item, vm.requestRevision, if (item["coupon"] is JsonObject) ({ identity.verifyDevice() }) else verify)
            }
        }
        if (preview != null && link != null && session != null && !(tab == 2 && deferLinkForKey)) key(vm.linkRevision) { LinkDialog(vm, link!!, preview!!, vm.linkRevision, verify) { deferredRevision = vm.linkRevision; walletAction = WalletAction.Add; tab = 2 } }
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
    "request_expired" -> R.string.request_expired
    "request_updated" -> R.string.request_updated
    "request_changed" -> R.string.request_changed
    "connection_ended" -> R.string.connection_ended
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
    "coupon_unavailable" -> R.string.connect_coupon_unavailable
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
@Composable internal fun Headline(text: String) { androidx.compose.material3.Text(text, fontFamily = FontFamily.SansSerif, style = MaterialTheme.typography.headlineSmall) }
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

@Composable private fun RequestList(vm: KeyalaViewModel, past: Boolean, unread: Int, keysTab: () -> Unit, select: (Boolean) -> Unit) {
    val pending by vm.requests.collectAsStateWithLifecycle(); val history by vm.history.collectAsStateWithLifecycle()
    val connected by vm.connected.collectAsStateWithLifecycle()
    val recent by vm.recentActivity.collectAsStateWithLifecycle()
    val keys by vm.keys.collectAsStateWithLifecycle()
    val badge = unreadLabel(unread)?.let { "  $it" }.orEmpty()
    Segments(stringResource(R.string.shell_wait) + badge, stringResource(R.string.shell_activity), past, select)
    val list = if (past) history.filterNot { it.text("status") == "pending" }.sortedByDescending { it.text("id") == recent } else pending
    if (list.isEmpty()) when {
        past -> Guide(R.drawable.ic_history, R.string.no_history, R.string.history_hint)
        keys.isEmpty() -> EmptyHome(R.string.first_key, R.drawable.spot_key, keysTab)
        else -> EmptyHome(R.string.caught_up, R.drawable.spot_check)
    }
    val zone = java.time.ZoneId.systemDefault()
    val times = if (past) list.associate { it.text("id") to it.activityTime(zone) } else emptyMap()
    list.groupBy { times[it.text("id")]?.toLocalDate() }.forEach { (date, rows) ->
        if (date != null) Text(date.toString(), style = MaterialTheme.typography.labelLarge)
        Surface(Modifier.fillMaxWidth(), shape = RoundedCornerShape(20.dp)) {
            Column(Modifier.animateContentSize()) { rows.forEach { item ->
                val id = item.text("id")
                val status = item.text("status")
                val estimate = !past || status == "uncertain"
                val agent = item.isAgentRequest()
                val name = if (agent) item.text("client_label").ifBlank { stringResource(R.string.agent_badge) } else item.obj("app").text("name")
                Row(Modifier.fillMaxWidth().clickable { vm.showRequest(id) }.padding(14.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    BadgedBox(badge = {
                        if (!past && vm.isUnread(id)) {
                            val desc = stringResource(R.string.flow_unread)
                            Badge(Modifier.semantics { contentDescription = desc }, containerColor = MaterialTheme.colorScheme.primary)
                        }
                    }) {
                        if (agent) AgentTerminalTile(Modifier.size(38.dp)) else Surface(shape = RoundedCornerShape(12.dp),
                            color = MaterialTheme.colorScheme.primary, contentColor = MaterialTheme.colorScheme.onPrimary) {
                            Box(Modifier.sizeIn(minWidth = 38.dp, minHeight = 38.dp), contentAlignment = Alignment.Center) { Text(name.take(1)) }
                        }
                    }
                    val stacked = androidx.compose.ui.platform.LocalDensity.current.fontScale >= 1.3f
                    val amount = if (estimate) money(item["estimated_usd"]) else item.actualAmount() ?: "—"
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(name, style = MaterialTheme.typography.titleMedium)
                        if (stacked) AmountText(amount)
                        if (agent) AgentSelfReported()
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            ProviderLogo(item.text("vendor"), 16.dp)
                            Text(if (past) (times[id]?.toLocalTime()?.toString() ?: "—") else item.text("model"), style = MaterialTheme.typography.bodySmall)
                        }
                        if (item["coupon"] is JsonObject) RequestChip(stringResource(R.string.flow_coupon), true)
                    }
                    Column(Modifier.widthIn(max = 110.dp), horizontalAlignment = Alignment.End) {
                        if (!stacked) AmountText(amount)
                        if (estimate) Text(stringResource(R.string.flow_estimate), style = MaterialTheme.typography.labelSmall)
                        if (past) RequestChip(if (status == "completed") stringResource(R.string.flow_done) else statusText(status), status == "completed", status == "uncertain")
                    }
                }
            }
        } }
        if (rows.any { it.text("status") == "uncertain" }) Text(stringResource(R.string.flow_uncertain), color = MaterialTheme.colorScheme.error)
    }
    if (past && vm.hasMoreHistory.collectAsStateWithLifecycle().value) Action(Text.More) { vm.moreHistory() }
    if (!connected) Hint(t(Text.Offline))
}
@Composable private fun NotificationSettings(vm: KeyalaViewModel, request: () -> Unit) {
    val requests by vm.requestAlerts.collectAsStateWithLifecycle()
    val daily by vm.dailyAlerts.collectAsStateWithLifecycle()
    val denied by vm.pushDenied.collectAsStateWithLifecycle()
    val context = LocalContext.current
    Panel {
        ToggleRow(t(Text.Requests), requests && !denied) { if (it) vm.enableAlert(false, request) else vm.updateAlert(false, false) }
        ToggleRow(stringResource(R.string.hub_daily), daily && !denied) { if (it) vm.enableAlert(true, request) else vm.updateAlert(true, false) }
    }
    if (denied) Hint(stringResource(R.string.enable_settings))
    Panel {
        PanelRow(stringResource(R.string.hub_system)) {
            context.startActivity(android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName))
        }
    }
}

private enum class PrefPage { Home, Account, Passkeys, Appearance, Language, Notifications, Usage, Routing, About }

@Composable private fun Settings(vm: KeyalaViewModel, identity: Identity, verify: suspend () -> Boolean, notifications: () -> Unit, serverSettings: () -> Unit, scroll: ScrollState, onNested: (Boolean) -> Unit) {
    var page by rememberSaveable { mutableStateOf(PrefPage.Home) }
    val nested = page != PrefPage.Home
    val back = { page = PrefPage.Home }
    DisposableEffect(nested) { onNested(nested); onDispose { onNested(false) } }
    LaunchedEffect(page) { scroll.scrollTo(0) }
    if (nested) DepthMotion(page, back)
    val session by vm.session.collectAsStateWithLifecycle(); val me by vm.me.collectAsStateWithLifecycle(); val preferences by vm.preferences.collectAsStateWithLifecycle(); val passkeys by vm.passkeys.collectAsStateWithLifecycle()
    var deviceAuth by remember { mutableStateOf(vm.vault.requireDeviceAuth) }
    var confirm by remember { mutableStateOf<Text?>(null) }; var fresh by remember { mutableStateOf<String?>(null) }; var password by remember { mutableStateOf(false) }; var removePasskey by remember { mutableStateOf<String?>(null) }
    val enabled by vm.pushEnabled.collectAsStateWithLifecycle()
    val denied by vm.pushDenied.collectAsStateWithLifecycle()
    val user = session?.user
    val account = listOfNotNull(user?.auth_provider, maskedEmail(user?.email.orEmpty())).joinToString("  ")
    val toggleAuth: (Boolean) -> Unit = { value ->
        vm.action { if (identity.verifyDevice()) { vm.vault.requireDeviceAuth = value; deviceAuth = value } }
    }
    val route = preferences.flag("openrouter_for_direct_apis")
    val version = "${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})"
    when (page) {
        PrefPage.Home -> {
            Text(t(Text.Account), style = MaterialTheme.typography.labelLarge)
            Panel {
                PanelRow(t(Text.Account), account, icon = R.drawable.ic_person) { page = PrefPage.Account }
                PanelRow(t(Text.Passkeys), passkeys.size.toString(), icon = R.drawable.ic_key) { page = PrefPage.Passkeys }
                ToggleRow(stringResource(R.string.hub_verify), deviceAuth, toggleAuth)
            }
            Text("Keyala", style = MaterialTheme.typography.labelLarge)
            Panel {
                PanelRow(stringResource(R.string.shell_appearance), stringResource(LocalAccent.current.title), icon = R.drawable.ic_palette) { page = PrefPage.Appearance }
                PanelRow(stringResource(R.string.app_language), androidx.compose.ui.platform.LocalConfiguration.current.locales[0].getDisplayName(), icon = R.drawable.ic_language) { page = PrefPage.Language }
                PanelRow(stringResource(R.string.hub_alerts), stringResource(if (enabled && !denied) R.string.hub_on else R.string.hub_off), icon = R.drawable.ic_bell) { page = PrefPage.Notifications }
            }
            Panel {
                PanelRow(t(Text.ProviderConnections), icon = R.drawable.ic_usage) { page = PrefPage.Usage }
                PanelRow(stringResource(R.string.hub_route), stringResource(if (route) R.string.hub_on else R.string.hub_off), icon = R.drawable.ic_route) { page = PrefPage.Routing }
            }
            Panel { PanelRow(stringResource(R.string.hub_help), version, icon = R.drawable.ic_info) { page = PrefPage.About } }
        }
        PrefPage.Appearance -> { FlowTitle(stringResource(R.string.shell_appearance), back); ThemePage() }
        PrefPage.Language -> { FlowTitle(stringResource(R.string.app_language), back); LanguagePage() }
        PrefPage.Notifications -> { FlowTitle(stringResource(R.string.hub_alerts), back); NotificationSettings(vm, notifications) }
        PrefPage.Usage -> ProviderConnections(vm, verify, back)
        PrefPage.Routing -> {
            FlowTitle(stringResource(R.string.hub_route), back)
            Panel {
                Row(Modifier.fillMaxWidth().padding(20.dp), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                    HomeIcon(R.drawable.ic_tabs)
                    HomeIcon(R.drawable.ic_next)
                    ProviderLogo("openrouter", 40.dp)
                    HomeIcon(R.drawable.ic_next)
                    ProviderLogo("openai", 40.dp)
                }
                ToggleRow(t(Text.Route), route) { value ->
                    vm.mutate("PATCH", "/v1/me/preferences", buildJsonObject { put("openrouter_for_direct_apis", value) }, verify)
                }
            }
            Hint(t(Text.RouteHint))
            Hint(t(Text.NoKeyFallback))
        }
        PrefPage.About -> {
            FlowTitle(stringResource(R.string.hub_help), back)
            Column(Modifier.fillMaxWidth().padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Image(androidx.compose.ui.res.painterResource(R.drawable.spot_koala), null, Modifier.size(100.dp))
                Headline("Keyala")
                Hint(version)
            }
            val uri = androidx.compose.ui.platform.LocalUriHandler.current
            Panel {
                PanelRow(stringResource(R.string.hub_support)) { uri.openUri("https://keyala.io/guide/") }
                PanelRow(stringResource(R.string.hub_contact)) { uri.openUri("https://keyala.io/support/") }
                PanelRow(stringResource(R.string.hub_licenses), "Apache 2.0") { uri.openUri("https://github.com/iamjoseph331/Keyala/blob/main/LICENSE") }
                PanelRow(t(Text.Server), vm.server.collectAsStateWithLifecycle().value, click = serverSettings)
            }
            ReportButton(vm)
            PrivacyDetails()
            Hint(stringResource(R.string.about_project))
        }
        PrefPage.Passkeys, PrefPage.Account -> {
            FlowTitle(t(if (page == PrefPage.Account) Text.Account else Text.Passkeys), back)
            Panel { PanelRow(account) }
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
            if (page == PrefPage.Account) {
                Panel { ToggleRow(stringResource(R.string.hub_verify), deviceAuth, toggleAuth) }
                Receipt {
                    Headline(t(Text.WebPassword))
                    Action(if (me.flag("has_password")) Text.ResetPassword else Text.Save) { password = true }
                    if (me.flag("has_password")) {
                        Hint(t(Text.ResetHint))
                        TextButton(onClick = { confirm = Text.WebPassword }) { Text(t(Text.Delete)) }
                    }
                }
                Panel {
                    PanelRow(t(Text.RevokeSessions)) { confirm = Text.RevokeSessions }
                    PanelRow(t(Text.Logout)) { confirm = Text.Logout }
                }
                OutlinedButton(onClick = { fresh = "delete" }, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp)) {
                    Text(t(Text.DeleteAccount), color = MaterialTheme.colorScheme.error)
                }
            }
        }
    }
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

@Composable internal fun RequestChip(label: String, positive: Boolean, warning: Boolean = false) {
    Surface(shape = RoundedCornerShape(8.dp), color = when {
        warning -> MaterialTheme.colorScheme.errorContainer
        positive -> MaterialTheme.colorScheme.secondaryContainer
        else -> MaterialTheme.colorScheme.surfaceVariant
    }) { Text(label, Modifier.padding(horizontal = 7.dp, vertical = 3.dp), style = MaterialTheme.typography.labelSmall) }
}

@Composable private fun RequestDialog(vm: KeyalaViewModel, request: JsonObject, revision: Int, verify: suspend () -> Boolean) {
    val ready by vm.connected.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val seconds = reviewCountdown(vm, request, revision)
    val stay = { vm.approvedHere.value = false }
    val grants by vm.grants.collectAsStateWithLifecycle()
    val status = request.text("status")
    val pending = status == "pending"
    val agent = request.isAgentRequest()
    val coupon = request["coupon"] as? JsonObject
    val grant = grants.find { it.text("id") == request.text("grant_id") }
    val active by produceState(!agent, grant, agent) {
        if (agent) while (true) {
            value = grant != null && agentGrantActive(grant, java.time.Instant.now())
            kotlinx.coroutines.delay(1000)
        } else value = true
    }
    val draft = rememberReviewDraft()
    val payload = request["payload"]
    val actual = request.actualAmount().takeUnless { status == "uncertain" }
    val modes = request.reviewModes()
    val approved by vm.approvedHere.collectAsStateWithLifecycle()
    val view = androidx.compose.ui.platform.LocalView.current
    val approvedLabel = stringResource(R.string.hub_approved)
    var acknowledged by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(approved) {
        if (approved && !acknowledged) {
            acknowledged = true
            if (android.os.Build.VERSION.SDK_INT >= 30) view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
            android.widget.Toast.makeText(view.context, approvedLabel, android.widget.Toast.LENGTH_SHORT).show()
        }
    }
    val revealSheet = remember { androidx.compose.animation.core.Animatable(if (android.animation.ValueAnimator.areAnimatorsEnabled()) .95f else 1f) }
    LaunchedEffect(Unit) { revealSheet.animateTo(1f, androidx.compose.animation.core.spring(dampingRatio = .82f)) }
    ModalBottomSheet(modifier = Modifier.graphicsLayer { scaleX = revealSheet.value }, onDismissRequest = vm::closeRequest, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.background) {
        BoxWithConstraints(Modifier.fillMaxWidth().imePadding().fillMaxHeight(.87f)) {
            Column(Modifier.fillMaxWidth().observeReview(seconds, stay)
                .verticalScroll(rememberScrollState()).heightIn(min = maxHeight).padding(horizontal = 18.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (agent) AgentIdentityHeader(request)
                else Text(request.obj("app").text("name"), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ProviderLogo(request.text("vendor"), 24.dp)
                    Text(providerTitle(request.text("vendor")) + "  /  " + request.text("model"), style = MaterialTheme.typography.bodyMedium)
                }
                if (request.billingVendor() != request.text("vendor")) Field(Text.Billing, providerTitle(request.billingVendor()))
                AmountText(actual ?: money(request["estimated_usd"]), MaterialTheme.typography.displaySmall)
                Text(t(if (actual != null) Text.Actual else Text.Estimate), style = MaterialTheme.typography.labelMedium)
                if (coupon != null) CouponCreditCard(coupon, compact = true)
                if (!pending) {
                    if (approved) {
                        val reveal = remember { androidx.compose.animation.core.Animatable(0f) }
                        LaunchedEffect(Unit) { reveal.animateTo(1f, androidx.compose.animation.core.tween(400)) }
                        Surface(shape = RoundedCornerShape(24.dp), color = MaterialTheme.colorScheme.primary) {
                            Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                                Box(Modifier.graphicsLayer { scaleX = reveal.value; scaleY = reveal.value }) { HomeIcon(R.drawable.ic_check) }
                                Text(approvedLabel)
                            }
                        }
                    }
                    RequestChip(statusText(status), status == "completed", status == "uncertain")
                    if (status == "uncertain") Text(stringResource(R.string.flow_uncertain), color = MaterialTheme.colorScheme.error)
                    RecordNotes(request)
                    ReportButton(vm, request, stay)
                }
                request.obj("key").takeIf { it.isNotEmpty() }?.let { saved ->
                    Field(Text.ApiKey, keyLabel(saved) + if (saved.flag("removed")) " • ${t(Text.KeyRemoved)}" else "")
                }
                listOf("key_version" to Text.KeyVersion, "input_tokens" to Text.InputTokens,
                    "output_tokens" to Text.OutputTokens, "upstream_model" to Text.RouteSummary).forEach { (field, label) ->
                    request.text(field).takeIf(String::isNotBlank)?.let { Field(label, it) }
                }
                if (!request.agentRequestHasPayload()) Hint(t(Text.Purged))
                else Receipt {
                    Text(stringResource(R.string.flow_what), style = MaterialTheme.typography.titleMedium)
                    if (!draft.expanded) Text(requestPreview(payload), maxLines = 5, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                    else JsonContent(payload)
                    TextButton(onClick = { draft.expanded = !draft.expanded }) {
                        Text(if (draft.expanded) stringResource(R.string.agent_hide_payload) else stringResource(R.string.flow_full, requestCharacterCount(payload)))
                    }
                }
                if (!pending && !request.flag("purged") && request["response"]?.let { it != JsonNull } == true) {
                    Headline(t(Text.Response))
                    JsonContent(request["response"])
                }
                Spacer(Modifier.weight(1f))
                ReturnBar(seconds, stay)
                if (pending) {
                    if (!active) Hint(t(Text.Expired))
                    ReviewControls(modes, request, ready && !busy, active && request.agentRequestHasPayload() &&
                        (coupon == null || coupon.text("status") == "active"), draft) { approve, choice ->
                        vm.requestDecision(request.text("id"), revision, approve, choice, verify)
                    }
                }
            }
        }
    }
}

@Composable private fun LinkDialog(vm: KeyalaViewModel, link: ReviewLink, preview: JsonObject, revision: Int, verify: suspend () -> Boolean, onAddKey: () -> Unit) {
    if (link.kind == "connect") {
        ConnectPage(vm, link, preview, revision, verify, onAddKey)
        return
    }
    val ready by vm.connected.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    ReviewDialog(if (link.kind == "login") t(Text.WebLogin) else t(Text.Review), vm::closeLink) {
        ServerLabel(vm); Hint(t(Text.Phishing)); Field(Text.Expires, preview.text("expires_at"))
        when(link.kind) {
            "enroll" -> {
                Field(Text.Vendor, providerTitle(preview.text("vendor"))); Field(Text.Status, statusText(preview.text("status"))); Field(Text.CandidateKey, preview.text("last4").ifBlank { "—" }); Hint(t(Text.EnrollmentHint))
                val expiry = remember(preview) { runCatching { java.time.Instant.parse(preview.text("expires_at")) }.getOrNull() }
                val remaining by produceState(0L, expiry) {
                    if (expiry != null) do {
                        value = java.time.Duration.between(java.time.Instant.now(), expiry).seconds.coerceAtLeast(0)
                        kotlinx.coroutines.delay(1000)
                    } while (value > 0)
                }
                if (expiry != null) Text("%d:%02d".format(remaining / 60, remaining % 60), style = MaterialTheme.typography.headlineSmall)
                when(preview.text("status")) {
                    "pending" -> Action(Text.Claim, ready && !busy && remaining > 0) { vm.decideLink(link, revision, "claim", policy("ask", ""), verify) }
                    "submitted" -> Action(Text.ConfirmKey, ready && !busy && remaining > 0) { vm.decideLink(link, revision, "confirm", policy("ask", ""), verify) }
                }
                if (preview.text("status") in listOf("claimed", "submitted")) Action(Text.Cancel) { vm.decideLink(link, revision, "cancel", policy("ask", ""), verify) }
            }
            "login" -> {
                Field(Text.Browser, preview.text("user_agent")); Field(Text.Country, preview.text("country")); Field(Text.Status, statusText(preview.text("status"))); Hint(t(Text.WebLoginHint))
                if (preview.text("status") == "pending") { Action(Text.Allow, ready && !busy) { vm.decideLink(link, revision, "approve", policy("ask", ""), verify) }; Action(Text.Deny, ready && !busy) { vm.decideLink(link, revision, "deny", policy("ask", ""), verify) } }
            }
        }
    }
}
@Composable private fun JsonContent(value: JsonElement?) { SelectionContainer { androidx.compose.material3.Text(value?.let { wireJson.encodeToString(JsonElement.serializer(), it) } ?: "—", fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall) } }
@Composable internal fun ReviewDialog(title: String, dismiss: () -> Unit, seconds: Int = 0, stay: () -> Unit = {}, content: @Composable ColumnScope.() -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = dismiss, properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxWidth().fillMaxHeight(0.94f).padding(12.dp), shape = RoundedCornerShape(20.dp)) {
            Column(Modifier.padding(20.dp).observeReview(seconds, stay)) {
                Row { androidx.compose.material3.Text(title, Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall, fontFamily = FontFamily.SansSerif); TextButton(onClick = dismiss) { androidx.compose.material3.Text(t(Text.Close)) } }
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
@Composable internal fun PolicyDialog(title: Text, wide: Boolean, once: Boolean, dismiss: () -> Unit, allowsTrust: Boolean = true, confirm: (JsonObject?) -> Unit) {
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
    val origin by vm.server.collectAsStateWithLifecycle()
    val methods by vm.methods.collectAsStateWithLifecycle()
    var username by remember(origin) { mutableStateOf("") }
    var password by remember(origin) { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text(t(Text.OperatorLogin)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(username, { username = it }, label = { Text(t(Text.Username)) }, singleLine = true)
                OutlinedTextField(password, { password = it }, label = { Text(t(Text.Password)) },
                    visualTransformation = PasswordVisualTransformation(), singleLine = true)
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val user = username.trim()
                val secret = password
                password = ""
                vm.signIn("password") { json("username" to user, "password" to secret) }
                dismiss()
            }, enabled = supportsPasswordSignIn(origin, methods) && username.isNotBlank() &&
                '@' !in username && password.isNotEmpty()) { Text(t(Text.SignIn)) }
        },
        dismissButton = { TextButton(onClick = dismiss) { Text(t(Text.Cancel)) } }
    )
}
@Composable private fun FreshDialog(vm: KeyalaViewModel, identity: Identity, delete: Boolean, dismiss: () -> Unit, submit: (suspend (ApiClient) -> JsonObject) -> Unit) {
    val me by vm.me.collectAsStateWithLifecycle(); val session by vm.session.collectAsStateWithLifecycle()
    var password by remember { mutableStateOf("") }; var confirmation by remember { mutableStateOf("") }
    val methods by vm.methods.collectAsStateWithLifecycle()
    val server by vm.server.collectAsStateWithLifecycle()
    val canUsePasskey = me.flag("has_passkey") && supportedPasskeys(server, methods)
    val enabled = !delete || confirmation == "DELETE"
    AlertDialog(onDismissRequest = dismiss, title = { androidx.compose.material3.Text(t(if (delete) Text.DeleteAccount else Text.FreshIdentity)) }, text = { Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (delete) {
            Text(t(Text.DeleteHint), color = MaterialTheme.colorScheme.error)
        } else Hint(stringResource(R.string.passkey_steps))
        if (delete) OutlinedTextField(confirmation, { confirmation = it }, label = { androidx.compose.material3.Text(t(Text.ConfirmDelete)) }, singleLine = true)
        if (canUsePasskey) Action(Text.Passkey, enabled) { submit { api -> buildJsonObject { put("passkey", identity.passkey(api.call("POST", "/v1/auth/passkey/options").jsonObject)) } } }
        when(session?.user?.auth_provider) {
            "google" -> if (methods.flag("google") && BuildConfig.GOOGLE_WEB_CLIENT_ID.isNotBlank()) {
                Action(Text.Google, enabled) { submit { json("id_token" to identity.google()) } }
            } else if (!canUsePasskey) Hint(stringResource(R.string.no_account_proof))
            "password" -> { if (!delete) Hint(stringResource(R.string.proof_password)); OutlinedTextField(password, { password = it }, visualTransformation = PasswordVisualTransformation(), label = { androidx.compose.material3.Text(stringResource(R.string.login_password)) }); Action(Text.Confirm, enabled && password.isNotEmpty()) { val secret = password; password = ""; submit { json("password" to secret) } } }
            "dev" -> Action(Text.Confirm, enabled) { submit { json("email" to session!!.user.email) } }
            else -> if (!canUsePasskey) Hint(stringResource(R.string.no_account_proof))
        }
    } }, confirmButton = {}, dismissButton = { TextButton(onClick = dismiss) { androidx.compose.material3.Text(t(Text.Cancel)) } })
}

@Composable internal fun policyDescription(value: JsonObject): String = when(value.text("mode")) {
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
