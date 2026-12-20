package io.keyala.android

import android.app.Application
import android.os.SystemClock
import java.time.Instant
import java.io.IOException
import androidx.core.content.edit
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.keyala.android.platform.SessionVault
import io.keyala.android.platform.inboxPrefs
import io.keyala.android.platform.syncRequestBadges
import io.keyala.android.platform.canNotify
import io.keyala.android.platform.pushToken
import io.keyala.android.platform.clearPush
import io.keyala.android.platform.PushTokens
import androidx.credentials.exceptions.NoCredentialException
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.CreateCredentialCancellationException
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.*
import kotlinx.serialization.json.*

@OptIn(kotlinx.coroutines.FlowPreview::class)
class KeyalaViewModel(application: Application) : AndroidViewModel(application) {
    val vault = SessionVault(application)
    var server = MutableStateFlow(vault.server)
        private set
    val session = MutableStateFlow(vault.load(server.value))
    val methods = MutableStateFlow(buildJsonObject {})
    val me = MutableStateFlow(buildJsonObject {})
    private val inbox = application.inboxPrefs()
    val pushEnabled = MutableStateFlow(inbox.getBoolean("push", false))
    val requestAlerts = MutableStateFlow(inbox.getBoolean("requests", pushEnabled.value))
    val dailyAlerts = MutableStateFlow(inbox.getBoolean("daily", pushEnabled.value))
    private var pendingAlert: Boolean? = null
    val pushDenied = MutableStateFlow(false)
    val approvedHere = MutableStateFlow(false)
    val inboxDestination = MutableStateFlow<Boolean?>(null)
    val recentActivity = MutableStateFlow<String?>(null)
    val unread = MutableStateFlow(0)
    private var opened = inbox.getStringSet("opened", emptySet()).orEmpty().toSet()

    fun markOpened(id: String) {
        opened = opened + id
        inbox.edit { putStringSet("opened", opened) }
        if (pushEnabled.value) getApplication<Application>().getSystemService(android.app.NotificationManager::class.java).cancel(id, id.hashCode())
        updateUnread()
    }

    internal fun isUnread(id: String) = id !in opened

    private fun updateUnread() {
        unread.value = unreadCount(requests.value, opened)
    }

    fun returnToInbox(activity: Boolean) {
        val item = detail.value ?: return
        if (activity && (!approvedHere.value || item.text("status") !in setOf("completed", "failed"))) return
        recentActivity.value = if (activity) item.text("id") else null
        val summary = JsonObject(item - "payload" - "response")
        history.value = listOf(summary) + history.value.filterNot { it.text("id") == item.text("id") }
        closeRequest()
        inboxDestination.value = activity
    }

    val requests = MutableStateFlow<List<JsonObject>>(emptyList())
    private val historyPageSize = 50
    val hasMoreHistory = MutableStateFlow(false)
    val history = MutableStateFlow<List<JsonObject>>(emptyList())
    val grants = MutableStateFlow<List<JsonObject>>(emptyList())
    val walletRefresh = MutableStateFlow(0)
    private val selectedWalletMetric = MutableStateFlow(if (vault.showWalletTokens) WalletMetric.Usage else WalletMetric.Money)
    internal val walletMetric = selectedWalletMetric.asStateFlow()
    val usageConnections = MutableStateFlow<List<JsonObject>>(emptyList())
    private var usageConnectionRevision = 0
    val providers = MutableStateFlow<List<JsonObject>>(emptyList())
    val keys = MutableStateFlow<List<JsonObject>>(emptyList())
    val passkeys = MutableStateFlow<List<JsonObject>>(emptyList())
    val preferences = MutableStateFlow(buildJsonObject {})
    val detail = MutableStateFlow<JsonObject?>(null)
    val link = MutableStateFlow<ReviewLink?>(null)
    val preview = MutableStateFlow<JsonObject?>(null)
    val linkLoading = MutableStateFlow(false)
    val linkLoadError = MutableStateFlow<String?>(null)
    val pendingAgentConnectCode = MutableStateFlow<String?>(null)
    val connectedAgentLabel = MutableStateFlow<String?>(null)
    val oauth = MutableStateFlow<JsonObject?>(null)
    val error = MutableStateFlow<String?>(null)
    val busy = MutableStateFlow(false)
    val connected = MutableStateFlow(false)
    private var generation = 0
    internal val sessionRevision get() = generation
    private var jobs = SupervisorJob()
    private var foreground = false
    private var widgetSync: Job? = null
    private var lastWidgetSync: Long? = null
    val alertGrant = MutableStateFlow<String?>(null)
    private var pendingGrantAlert: String? = null

    fun openGrantAlert(id: String) {
        if (session.value == null) return
        pendingGrantAlert = id
        refresh()
    }
    val widgetTab = MutableStateFlow<String?>(null)
    private var live: Job? = null
    private var refreshing = false
    private var flowId: String? = null
    private val requestSelection = ReviewSelection<String>()
    private val linkSelection = ReviewSelection<ReviewLink>()
    val requestRevision get() = requestSelection.revision
    val linkRevision get() = linkSelection.revision
    private var pendingRequest: String? = null
    private var pushCleanup: Job? = null
    val coupons = CouponController(viewModelScope, unauthorized = { clearSession(preserveCoupon = true) })
    private val api get() = ApiClient(server.value, session.value?.session_token)
    init {
        coupons.bind(server.value, session.value?.session_token)
        if (session.value == null && WidgetCache.read(application) != null) WidgetCache.clear(application)
        launch { methods.value = api.call("GET", "/v1/auth/methods").jsonObject }; if (session.value != null) refresh()
        viewModelScope.launch { PushTokens.flow.collect { if (it != null && session.value != null) registerPush() } }
    }
    private fun launch(quietTransient: Boolean = false, block: suspend () -> Unit) {
        val epoch = generation
        viewModelScope.launch(jobs) {
            try { block() } catch (e: CancellationException) { throw e } catch (e: Exception) {
                if (epoch == generation && e !is GetCredentialCancellationException && e !is CreateCredentialCancellationException) {
                    if (e is IOException && e !is ApiException) connected.value = false
                    // An edge 502/503/504 or a dropped connection on a background refresh is retried by the next tick, not shown.
                    if (quietTransient && isTransient(e)) { connected.value = false; return@launch }
                    if (e is ApiException && e.status == 401 && e.code == "unauthorized" && session.value != null) clearSession()
                    error.value = if (e is ApiException) encodeAgentPolicyError(e.code, e.message) ?: e.code.takeIf { it in listOf("trust_not_allowed", "policy_not_allowed_yet", "reauth_failed", "invalid_key", "request_in_flight", "no_key", "route_changed", "invalid_password", "provider_unavailable", "provider_permission_required", "coupon_not_found", "coupon_revoked", "coupon_expired", "coupon_exhausted", "coupon_claim_limit", "coupon_model_not_allowed", "coupon_policy_required", "mock_account_restricted") } ?: "http_${e.status}" else if (e is NoCredentialException) "no_credentials" else if (e.message == "passkey_association") "passkey_association" else if (e.message == "google_not_configured") "google_not_configured" else "network_error"
                }
            }
        }
    }
    private fun reset() {
        coupons.bind(server.value, null)
        widgetSync?.cancel()
        widgetSync = null
        lastWidgetSync = null
        widgetTab.value = null
        WidgetCache.clear(getApplication())
        usageConnections.value = emptyList()
        connected.value = false
        generation++; jobs.cancel(); jobs = SupervisorJob(); live = null; refreshing = false
        clearStatementCache(getApplication())
        pendingAlert = null
        pendingGrantAlert = null
        alertGrant.value = null
        opened = emptySet()
        inbox.edit { remove("opened") }
        unread.value = 0
        approvedHere.value = false
        recentActivity.value = null
        inboxDestination.value = null
        requests.value = emptyList(); history.value = emptyList(); hasMoreHistory.value = false; grants.value = emptyList(); keys.value = emptyList(); providers.value = emptyList(); passkeys.value = emptyList()
        requestSelection.select(null); linkSelection.select(null); detail.value = null; preview.value = null; linkLoading.value = false; linkLoadError.value = null; pendingAgentConnectCode.value = null; connectedAgentLabel.value = null; me.value = buildJsonObject {}; preferences.value = buildJsonObject {}; oauth.value = null; flowId = null; busy.value = false; error.value = null
    }
    fun changeServer(raw: String) {
        val origin = runCatching { canonicalOrigin(raw, BuildConfig.DEBUG) }.getOrElse { error.value = "invalid_server"; return }
        reset(); methods.value = buildJsonObject {}; pendingRequest = null; pushCleanup = viewModelScope.launch { runCatching { clearPush(getApplication()) } }; vault.server = origin; server.value = origin; session.value = vault.load(origin); link.value = null
        coupons.bind(origin, session.value?.session_token)
        launch { methods.value = api.call("GET", "/v1/auth/methods").jsonObject }; refresh(); registerPush(); startLive()
    }
    fun clearSession(preserveCoupon: Boolean = false) {
        val pendingCoupon = if (preserveCoupon) coupons.state.value.code else null
        val pendingLink = link.value
        vault.clear(server.value); reset(); pendingLink?.let { linkSelection.select(it) }; pendingRequest = null; session.value = null; pushCleanup = viewModelScope.launch { runCatching { clearPush(getApplication()) } }; startLive()
        pendingCoupon?.let(coupons::openCode)
    }
    fun signIn(kind: String, proof: suspend (ApiClient) -> JsonObject) = action {
        if (kind == "passkey") checkPasskeyAssociation(getApplication(), server.value)
        val response = api.call("POST", "/v1/auth/$kind", proof(api))
        val value = wireJson.decodeFromJsonElement<StoredSession>(response)
        if (response.jsonObject.text("scope") == "web") {
            runCatching { ApiClient(server.value, value.session_token).call("POST", "/v1/me/logout") }
            throw ApiException(403, "web_session_not_allowed", "")
        }
        vault.save(server.value, value); session.value = value
        coupons.bind(server.value, value.session_token, resumeSignIn = true)
        refresh(); registerPush(); startLive(); loadLink(); pendingRequest?.let(::showRequest)
    }
    fun action(block: suspend () -> Unit) {
        if (busy.value) return
        busy.value = true
        val epoch = generation
        launch { try { block() } finally { if (epoch == generation) busy.value = false } }
    }
    fun refreshFromToolbar() {
        walletRefresh.update { it + 1 }
        refresh()
    }
    internal fun setWalletMetric(metric: WalletMetric) {
        vault.showWalletTokens = metric == WalletMetric.Usage
        selectedWalletMetric.value = metric
    }
    private var decisionRevision = 0
    fun refresh() {
        refreshWidgets()
        if (session.value == null || refreshing) return
        refreshing = true
        // An alert received mid-refresh needs a grant read started after that tap.
        val alert = pendingGrantAlert
        pendingGrantAlert = null
        val revisionAtStart = decisionRevision
        val startedAt = System.currentTimeMillis()
        val epoch = generation
        launch(quietTransient = true) {
            try {
                val client = api
                coroutineScope {
                    val pending = async {
                        val rows = mutableListOf<JsonObject>()
                        var cursor = ""
                        do {
                            val page = client.call("GET", "/v1/me/requests?status=pending&limit=100$cursor").objects()
                            rows.addAll(page)
                            val next = page.lastOrNull()?.text("id") ?: break
                            if (page.size < 100 || cursor == "&before_id=$next") break
                            cursor = "&before_id=$next"
                        } while (isActive)
                        rows.distinctBy { it.text("id") }
                    }
                    val past = async { client.call("GET", "/v1/me/requests?limit=${historyPageSize + 1}").objects() }
                    val apps = async { client.call("GET", "/v1/me/grants").objects() }
                    val stored = async { client.call("GET", "/v1/me/keys").objects() }
                    val account = async { client.call("GET", "/v1/me").jsonObject }
                    val prefs = async { client.call("GET", "/v1/me/preferences").jsonObject }
                    val credentials = async { client.call("GET", "/v1/me/passkeys").objects() }
                    val results = listOf(pending.await(), past.await(), apps.await(), stored.await(), credentials.await())
                    val user = account.await(); val preference = prefs.await()
                    if (epoch != generation) return@coroutineScope
                    if (revisionAtStart != decisionRevision) {
                        if (pendingGrantAlert == null) pendingGrantAlert = alert
                        return@coroutineScope
                    }
                    connected.value = true
                    val pendingItems = results[0]
                    val ids = pendingItems.map { it.text("id") }.toSet()
                    opened = opened.intersect(ids + listOfNotNull(detail.value?.text("id")))
                    inbox.edit { putStringSet("opened", opened) }
                    if (requestAlerts.value) getApplication<Application>().syncRequestBadges(ids - opened, startedAt)
                    requests.value = pendingItems
                    updateUnread()
                    // Route only after loading grants, including a successful empty result.
                    grants.value = results[2]
                    if (alert != null && pendingGrantAlert == null) alertGrant.value = alert
                    // One extra row distinguishes a full final page from a page with a successor.
                    val page = results[1]
                    val previous = history.value
                    val overlap = page.getOrNull(historyPageSize)?.text("id")
                    val index = previous.indexOfFirst { it.text("id") == overlap }
                    if (index < 0) {
                        history.value = page.take(historyPageSize)
                        hasMoreHistory.value = overlap != null
                    } else {
                        history.value = page.take(historyPageSize) + previous.drop(index)
                    }
                    keys.value = results[3]; passkeys.value = results[4]; me.value = user; preferences.value = preference
                }
                detail.value?.text("id")?.let { id -> val revision = requestRevision; val result = client.call("GET", "/v1/me/requests/$id").jsonObject; if (requestSelection.matches(id, revision) && revisionAtStart == decisionRevision) detail.value = result }
                if (link.value != null && link.value?.kind != "connect") loadLink()
                flowId?.let { oauth.value = client.call("GET", "/v1/me/oauth/openrouter/flows/$it").jsonObject }
            } finally {
                if (epoch == generation) {
                    refreshing = false
                    if (pendingGrantAlert != null) refresh()
                }
            }
        }
    }
    fun moreHistory() = action {
        if (!hasMoreHistory.value) return@action
        val cursor = history.value.lastOrNull()?.text("id") ?: return@action
        val more = api.call("GET", "/v1/me/requests?limit=${historyPageSize + 1}&before_id=$cursor").objects()
        currentCoroutineContext().ensureActive()
        if (history.value.lastOrNull()?.text("id") != cursor) return@action
        history.value = (history.value + more.take(historyPageSize)).distinctBy { it.text("id") }
        hasMoreHistory.value = more.size > historyPageSize && history.value.last().text("id") != cursor
    }
    fun showRequest(id: String) {
        if (!Regex("[A-Za-z0-9_-]{1,128}").matches(id)) return
        pendingRequest = id
        if (session.value == null) return
        approvedHere.value = false
        val revision = requestSelection.select(id)
        detail.value = null
        launch { val result = api.call("GET", "/v1/me/requests/$id").jsonObject; if (requestSelection.matches(id, revision)) { detail.value = result; pendingRequest = null } }
    }
    fun closeRequest() { approvedHere.value = false; requestSelection.select(null); detail.value = null; pendingRequest = null }
    fun receive(raw: String) {
        couponCode(raw, server.value)?.let { coupons.openCode(it); return }
        if (raw.startsWith("keyala://oauth/openrouter")) { refresh(); return }
        val parsed = reviewLink(raw, server.value) ?: run { error.value = "invalid_link"; return }
        if (parsed.kind == "connect") { closeLink(); pendingAgentConnectCode.value = parsed.id; return }
        openReviewLink(parsed)
    }
    fun clearPendingAgentConnectCode() { pendingAgentConnectCode.value = null }
    fun reviewConnectCode(raw: String) {
        val code = pairingCode(raw) ?: run { error.value = "invalid_link"; return }
        pendingAgentConnectCode.value = null
        val parsed = reviewLink("keyala://connect/$code", server.value) ?: run { error.value = "invalid_link"; return }
        openReviewLink(parsed)
    }
    private fun openReviewLink(parsed: ReviewLink) {
        linkSelection.select(parsed); linkLoading.value = false; link.value = parsed; preview.value = null; linkLoadError.value = null; loadLink()
    }
    fun code(value: String) {
        if (value.startsWith("KC-")) receive(value) else receive("keyala://connect/${value.trim().uppercase()}")
    }
    private fun linkPath(value: ReviewLink): String = "/v1/me/${if (value.kind == "login") "web-login" else value.kind}/${value.id}"
    internal fun reloadConnection() {
        val current = link.value ?: return
        if (current.kind == "connect") openReviewLink(current)
    }
    fun loadLink() {
        val selected = link.value ?: return
        if (session.value == null) return
        if (selected.kind == "connect" && linkLoading.value) return
        val revision = linkRevision
        if (selected.kind != "connect") {
            launch { val result = api.call("GET", linkPath(selected)).jsonObject; if (linkSelection.matches(selected, revision)) preview.value = result }
            return
        }
        linkLoading.value = true
        linkLoadError.value = null
        val epoch = generation
        viewModelScope.launch(jobs) {
            try {
                val result = api.call("GET", linkPath(selected)).jsonObject
                if (epoch == generation && linkSelection.matches(selected, revision)) preview.value = result
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (epoch == generation && linkSelection.matches(selected, revision)) {
                    linkLoadError.value = if (e is ApiException && e.status in listOf(404, 410)) "invalid_link" else "network_error"
                    if (e is IOException && e !is ApiException) connected.value = false
                    if (e is ApiException && e.status == 401 && e.code == "unauthorized") clearSession()
                }
            } finally {
                if (epoch == generation && linkSelection.matches(selected, revision)) linkLoading.value = false
            }
        }
    }
    fun closeLink() { linkSelection.select(null); link.value = null; preview.value = null; linkLoading.value = false; linkLoadError.value = null }
    fun decideLink(selected: ReviewLink, revision: Int, decision: String, policy: JsonObject, verify: suspend () -> Boolean, billingVendor: String? = null, keyId: String? = null) = action {
        if (!connected.value) { error.value = "network_error"; return@action }
        if (!linkSelection.matches(selected, revision)) return@action
        val shown = preview.value ?: return@action
        if (decision in listOf("approve", "confirm", "claim") && !verify()) return@action
        currentCoroutineContext().ensureActive()
        if (!connected.value || !linkSelection.matches(selected, revision)) return@action
        val body = if (selected.kind == "connect" && decision == "approve") shown.connectApproval(policy, billingVendor ?: shown.billingVendor(), keyId) else buildJsonObject {}
        val result = try {
            api.call("POST", "${linkPath(selected)}/$decision", body)
        } catch (e: ApiException) {
            if (selected.kind != "connect" || e.status != 409 || e.code != "coupon_unavailable") throw e
            if (linkSelection.matches(selected, revision)) {
                error.value = "coupon_unavailable"
                reloadConnection()
            }
            return@action
        }
        if (linkSelection.matches(selected, revision)) {
            if (selected.kind == "connect" && decision == "approve" && shown.isAgent()) connectedAgentLabel.value = shown.text("client_label")
            if (selected.kind == "enroll" && decision == "confirm") {
                android.widget.Toast.makeText(getApplication<Application>(), R.string.flow_added, android.widget.Toast.LENGTH_SHORT).show()
            }
            if (selected.kind == "enroll" && decision == "claim") preview.value = result.jsonObject else closeLink()
        }
        refresh()
    }
    fun requestDecision(id: String, revision: Int, approve: Boolean, policy: JsonObject?, verify: suspend () -> Boolean) = action {
        if (!connected.value) { error.value = "network_error"; return@action }
        if (!requestSelection.matches(id, revision)) return@action
        val reviewedRequest = detail.value?.takeIf { it.text("id") == id && it.text("status") == "pending" } ?: return@action
        if (approve && (policy?.text("mode") ?: "once") !in reviewedRequest.reviewModes()) return@action
        val sessionEpoch = generation
        val currentRequest = requestDecisionSnapshotAfterVerification(
            reviewedRequest = reviewedRequest,
            expectedSessionEpoch = sessionEpoch.toLong(),
            currentSessionEpoch = { generation.toLong() },
            approve = approve,
            verify = verify,
            stillCurrent = { connected.value && requestSelection.matches(id, revision) },
            latestRequest = { api.call("GET", "/v1/me/requests/$id").jsonObject },
            onChanged = { latest ->
                // Invalidate older refreshes without posting a decision on changed terms.
                decisionRevision++
                detail.value = latest
                error.value = latest.decisionChangeError()
            },
            latestAgentGrant = { grantId -> api.call("GET", "/v1/me/grants").objects().firstOrNull { it.text("id") == grantId } },
        ) ?: return@action
        currentCoroutineContext().ensureActive()
        if (generation != sessionEpoch || !connected.value || !requestSelection.matches(id, revision)) return@action
        if (approve && policy?.text("mode") == "trust" && !currentRequest.requestAllowsTrust()) { error.value = "trust_not_allowed"; return@action }
        val body = buildJsonObject { if (policy != null) put("policy", policy) }
        val result = api.call("POST", "/v1/me/requests/${id}/${if (approve) "approve" else "deny"}", body).jsonObject
        if (generation != sessionEpoch) return@action
        decisionRevision++
        if (requestSelection.matches(id, revision)) {
            detail.value = result
            if (result.text("status") != "pending") {
                requests.value = requests.value.filterNot { it.text("id") == id }
                updateUnread()
                if (approve) approvedHere.value = true
                else if (result.text("status") == "denied") returnToInbox(false)
            }
        }
        refresh()
    }
    fun updateAgentPolicy(id: String, policy: JsonObject, verify: suspend () -> Boolean, stillSelected: () -> Boolean, done: () -> Unit) = action {
        if (!connected.value) { error.value = "network_error"; return@action }
        val sessionEpoch = generation
        val latest = revalidateAgentGrantAfterAuth(
            id = id,
            verify = verify,
            stillSelected = { generation == sessionEpoch && connected.value && stillSelected() },
            loadLatest = { api.call("GET", "/v1/me/grants").objects().firstOrNull { it.text("id") == id } },
        ) ?: run { refresh(); return@action }
        currentCoroutineContext().ensureActive()
        if (generation != sessionEpoch || !connected.value || !stillSelected() || !agentGrantActive(latest, java.time.Instant.now())) return@action
        api.call("PATCH", "/v1/me/grants/$id", buildJsonObject { put("policy", policy) })
        currentCoroutineContext().ensureActive()
        if (generation == sessionEpoch && stillSelected()) done()
        refresh()
    }
    private val walletPrefs = application.getSharedPreferences("provider_list", 0)
    internal val providerList = MutableStateFlow(runCatching {
        wireJson.decodeFromString<ProviderList>(walletPrefs.getString("list", "{}")!!)
    }.getOrDefault(ProviderList()))

    internal fun saveProviders(value: ProviderList) {
        providerList.value = value
        walletPrefs.edit { putString("list", wireJson.encodeToString(ProviderList.serializer(), value)) }
    }

    internal fun removeProvider(selection: ProviderRemoval, input: String, verify: suspend () -> Boolean, done: () -> Unit) = action {
        if (session.value == null || generation != selection.revision || !selection.confirms(input)) return@action
        val client = api
        var verified = false
        try {
            val removed = if (selection.reviewed.isEmpty()) selection.accepts(keys.value) else selection.execute(
                input, { generation }, { verify().also { verified = it } },
                fetch = { client.call("GET", "/v1/me/keys") },
                delete = { id ->
                    client.call("DELETE", "/v1/me/keys/$id")
                    currentCoroutineContext().ensureActive()
                    decisionRevision++
                    keys.update { rows -> rows.filterNot { it.text("id") == id } }
                    usageConnections.update { rows -> rows.filterNot { it.text("key_id") == id } }
                },
                publish = { decisionRevision++; keys.value = it },
            )
            if (removed) saveProviders(providerList.value.hide(selection.vendor, keys.value.vendors()))
            else if (verified || selection.reviewed.isEmpty()) error.value = "provider_changed"
        } finally {
            if (generation == selection.revision) {
                done()
                if (verified) { loadUsageConnections(); refreshFromToolbar() }
            }
        }
    }

    fun mutate(method: String, path: String, body: JsonObject? = null, verify: suspend () -> Boolean = { true }, done: (JsonElement) -> Unit = {}) = action {
        if (!verify()) return@action
        currentCoroutineContext().ensureActive()
        val result = api.call(method, path, body)
        currentCoroutineContext().ensureActive()
        done(result); refresh()
        if (path.startsWith("/v1/me/keys/")) {
            val keyId = path.removePrefix("/v1/me/keys/").substringBefore('/')
            if (method == "DELETE") usageConnections.update { list -> list.filterNot { it.text("key_id") == keyId } }
            if (path.endsWith("/secret")) usageConnections.update { list ->
                list.map { connection ->
                    if (connection.text("key_id") == keyId) JsonObject(connection + ("latest" to JsonNull)) else connection
                }
            }
            loadUsageConnections()
        }
    }
    fun loadUsageConnections() {
        if (session.value == null) return
        val epoch = generation
        val revision = ++usageConnectionRevision
        launch {
            val connections = api.call("GET", usageConnectionsPath).objects()
            if (epoch == generation && revision == usageConnectionRevision) usageConnections.value = connections
        }
    }
    fun changeUsageConnection(
        method: String,
        path: String,
        body: JsonObject? = null,
        verify: suspend () -> Boolean,
        done: () -> Unit = {},
    ) = action {
        if (!verify()) return@action
        currentCoroutineContext().ensureActive()
        val result = api.call(method, path, body)
        currentCoroutineContext().ensureActive()
        usageConnectionRevision++
        usageConnections.update { list ->
            if (method == "DELETE") list.filterNot { it.text("id") == path.substringAfterLast('/') }
            else {
                val connection = result.jsonObject
                val id = connection.text("id")
                list.map { if (it.text("id") == id) connection else it }.let { updated ->
                    if (updated.any { it.text("id") == id }) updated else updated + connection
                }
            }
        }
        done()
    }
    fun loadProviders() = launch {
        if (providers.value.isEmpty()) providers.value = api.call("GET", "/v1/providers").objects()
    }
    suspend fun walletGet(path: String): JsonElement = api.call("GET", path)
    suspend fun statementFile(path: String, mime: String): ByteArray = api.download(path, mime)

    fun startOAuth(project: String?, open: (String) -> Unit) = action {
        val result = api.call("POST", "/v1/me/oauth/openrouter", buildJsonObject {
            project?.let { put("project", it) }
        }).jsonObject
        val url = java.net.URI(result.text("auth_url"))
        require(url.scheme == "https" || (BuildConfig.DEBUG && result.text("auth_url").startsWith(server.value + "/")))
        flowId = result.text("flow_id"); oauth.value = result; open(result.text("auth_url"))
    }
    fun cancelOAuth() = action {
        flowId?.let { oauth.value = api.call("POST", "/v1/me/oauth/openrouter/flows/$it/cancel").jsonObject }; refresh()
    }
    fun logout() = action {
        val failure = runCatching { api.call("POST", "/v1/me/logout") }.exceptionOrNull()
        if (failure is CancellationException) throw failure
        closeLink(); clearSession()
        if (failure != null && !(failure is ApiException && failure.status == 401)) error.value = "logout_unconfirmed"
    }
    fun deleteAccount(proof: suspend (ApiClient) -> JsonObject) = action {
        val body = buildJsonObject { put("confirm", "DELETE"); proof(api).forEach { (k, v) -> put(k, v) } }
        api.call("POST", "/v1/me/delete", body); closeLink(); clearSession()
    }
    fun addPasskey(proof: suspend (ApiClient) -> JsonObject, create: suspend (JsonObject) -> JsonObject) = action {
        val options = api.call("POST", "/v1/me/passkeys/register/options", proof(api)).jsonObject
        api.call("POST", "/v1/me/passkeys/register", create(options)); refresh()
    }
    private fun refreshWidgets() {
        if (!foreground || session.value == null || widgetSync?.isActive == true) return
        val now = SystemClock.elapsedRealtime()
        if (lastWidgetSync?.let { now - it < 60_000 } == true) return
        val context = getApplication<Application>()
        if (!WidgetCache.installed(context)) return
        val epoch = generation
        val client = api
        if (WidgetCache.read(context)?.writtenAt?.let { System.currentTimeMillis() - it in 0..59_999L } == true) return
        lastWidgetSync = now
        widgetSync = viewModelScope.launch(jobs) {
            try {
                val today = widgetDate()
                val snapshot = coroutineScope {
                    val end = today.plusDays(1).toString()
                    val spend = async {
                        client.call("GET", walletPath("/v1/me/usage", "from" to today.minusDays(29).toString(),
                            "to" to end, "bucket" to "day", "group_by" to "vendor")).jsonObject
                    }
                    val daily = async {
                        client.call("GET", walletPath("/v1/me/usage", "from" to today.minusDays(13).toString(),
                            "to" to end, "bucket" to "day")).jsonObject
                    }
                    val inbox = async { client.call("GET", "/v1/me/inbox-summary").jsonObject }
                    buildWidgetSnapshot(spend.await(), daily.await(), inbox.await(), today, Instant.now())
                }
                currentCoroutineContext().ensureActive()
                if (epoch == generation && foreground) WidgetCache.write(context, snapshot)
            } catch (e: CancellationException) { throw e } catch (_: Exception) {
                // A failed or incomplete refresh leaves the previous snapshot intact.
            }
        }
    }
    fun setForeground(active: Boolean) { foreground = active; if (active) { refresh(); registerPush(); startLive() } else { live?.cancel(); live = null; widgetSync?.cancel() } }
    fun enableAlert(daily: Boolean, request: () -> Unit) {
        pendingAlert = daily
        if (getApplication<Application>().canNotify()) completePermission() else request()
    }

    fun completePermission() {
        val daily = pendingAlert ?: return
        pendingAlert = null
        if (getApplication<Application>().canNotify()) updateAlert(daily, true)
        else {
            pushDenied.value = true
            inbox.edit { putBoolean("denied", true) }
        }
    }

    fun updateAlert(daily: Boolean, enabled: Boolean) {
        if (daily) dailyAlerts.value = enabled else requestAlerts.value = enabled
        val any = dailyAlerts.value || requestAlerts.value
        pushEnabled.value = any
        inbox.edit {
            putBoolean("push", any)
            putBoolean("requests", requestAlerts.value)
            putBoolean("daily", dailyAlerts.value)
            putBoolean("denied", false)
        }
        if (!enabled) {
            val manager = getApplication<Application>().getSystemService(android.app.NotificationManager::class.java)
            manager.activeNotifications.filter { (it.tag?.startsWith("req_") != true) == daily }.forEach { manager.cancel(it.tag, it.id) }
        }
        if (any) registerPush()
        else pushCleanup = viewModelScope.launch { runCatching { clearPush(getApplication()) } }
    }

    fun registerPush() {
        val allowed = getApplication<Application>().canNotify()
        pushDenied.value = !allowed && (pushEnabled.value || inbox.getBoolean("denied", false))
        if (!allowed || !pushEnabled.value || session.value == null) return
        val epoch = generation
        launch {
            pushCleanup?.join()
            val token = runCatching { pushToken(getApplication()) }.getOrNull() ?: return@launch
            if (pushEnabled.value && epoch == generation && session.value != null) runCatching { api.call("POST", "/v1/me/devices", json("fcm_token" to token)) }
        }
    }
    private fun startLive() {
        live?.cancel()
        if (!foreground || session.value == null) return
        live = viewModelScope.launch(jobs) {
            while (isActive) {
                coroutineScope {
                    val sse = launch { try { api.events().debounce(400).collect { refresh() } } catch (_: IOException) {} }
                    repeat(6) { delay(5000); refresh() }
                    sse.cancel()
                }
            }
        }
    }
    override fun onCleared() { jobs.cancel() }
}
