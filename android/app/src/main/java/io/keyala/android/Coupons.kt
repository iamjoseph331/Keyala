package io.keyala.android

import java.net.URI
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.*
import kotlinx.serialization.json.*

/** Coupon codes are case-sensitive and must never be trimmed or normalized. */
fun couponCode(raw: String, server: String): String? {
    val pattern = Regex("KC-[A-Za-z0-9_-]{22}")
    if (pattern.matches(raw)) return raw
    return runCatching {
        val uri = URI(raw)
        require(uri.rawUserInfo == null && uri.rawQuery == null && uri.rawFragment == null)
        require(uri.rawPath == uri.path)
        val code = when {
            uri.scheme == "keyala" && uri.host == "coupon" && uri.port == -1 -> uri.path.removePrefix("/")
            uri.scheme == "https" && canonicalOrigin("https://${uri.rawAuthority}", false) == server && uri.path.startsWith("/coupon/") -> uri.path.removePrefix("/coupon/")
            else -> return null
        }
        code.takeIf(pattern::matches)
    }.getOrNull()
}

data class CouponState(
    val visible: Boolean = false,
    val code: String? = null,
    val preview: JsonObject? = null,
    val coupons: List<JsonObject> = emptyList(),
    val selected: JsonObject? = null,
    val loading: Boolean = false,
    val claiming: Boolean = false,
    val error: String? = null,
    val uncertain: Boolean = false,
    val signedIn: Boolean = false,
)

/** Read recovery after an unknown claim outcome never automatically repeats the mutation. */
class CouponController(
    private val scope: CoroutineScope,
    private val client: (String, String) -> ApiClient = { origin, token -> ApiClient(origin, token) },
    private val unauthorized: () -> Unit = {},
) {
    private val mutable = MutableStateFlow(CouponState())
    val state = mutable.asStateFlow()
    private var origin = ""
    private var token: String? = null
    private var epoch = 0
    private var revision = 0
    private var read: Job? = null
    private var mutation: Job? = null
    private var detailId: String? = null
    private val unknown = mutableSetOf<String>()
    // A claimed coupon does not always include the original amount. Only reuse a
    // preview from this session with exactly the same batch ID.
    private val amounts = mutableMapOf<String, JsonElement>()
    private fun withAmount(coupon: JsonObject): JsonObject {
        val total = amounts[coupon.text("batch_id")] ?: return coupon
        return JsonObject(mapOf("per_coupon_usd" to total) + coupon)
    }

    fun bind(server: String, sessionToken: String?, resumeSignIn: Boolean = false) {
        val previous = state.value
        val resume = resumeSignIn && origin == server && token == null && sessionToken != null
        epoch++; revision++; read?.cancel(); mutation?.cancel(); unknown.clear(); amounts.clear(); detailId = null
        origin = server; token = sessionToken
        mutable.value = CouponState(signedIn = sessionToken != null,
            visible = resume && previous.code != null,
            code = if (resume) previous.code else null)
        if (state.value.visible) refresh()
    }
    fun openCode(code: String) {
        require(Regex("KC-[A-Za-z0-9_-]{22}").matches(code))
        if (state.value.claiming) return
        revision++; read?.cancel(); detailId = null
        mutable.value = state.value.copy(visible = true, code = code, preview = null, selected = null,
            loading = false, error = null, uncertain = code in unknown)
        refresh()
    }
    fun openList() {
        if (state.value.claiming) return
        revision++; read?.cancel(); detailId = null
        mutable.value = state.value.copy(visible = true, code = null, preview = null, selected = null,
            loading = false, error = null, uncertain = false)
        refresh()
    }
    fun select(coupon: JsonObject) {
        revision++; read?.cancel(); detailId = coupon.text("id")
        mutable.value = state.value.copy(selected = coupon, code = null, preview = null, loading = false, error = null, uncertain = false)
        refresh()
    }
    fun back() {
        if (!state.value.signedIn) close(abandon = true)
        else if (state.value.code != null || detailId != null) openList()
        else close()
    }
    fun close(abandon: Boolean = false) {
        revision++; read?.cancel()
        if (abandon) detailId = null
        mutable.value = state.value.copy(visible = false, loading = false,
            code = if (abandon) null else state.value.code,
            preview = if (abandon) null else state.value.preview,
            selected = if (abandon) null else state.value.selected,
            error = if (abandon) null else state.value.error,
            uncertain = if (abandon) false else state.value.uncertain)
    }
    fun refresh() {
        val auth = token ?: return
        if (state.value.claiming) return
        read?.cancel()
        val generation = epoch; val visit = ++revision
        val code = state.value.code
        val selectedId = detailId
        val api = client(origin, auth)
        mutable.value = state.value.copy(loading = true, error = null)
        read = scope.launch {
            try {
                val value = api.call("GET", if (code != null) "/v1/me/coupons/$code" else "/v1/me/coupons")
                if (generation != epoch || visit != revision) return@launch
                if (code != null) {
                    val preview = value.jsonObject
                    val batch = preview.text("batch_id")
                    if (batch.isNotBlank()) preview["per_coupon_usd"]?.let { amounts[batch] = it }
                    unknown.remove(code)
                    mutable.value = state.value.copy(preview = preview, uncertain = false)
                } else {
                    val coupons = value.objects().map(::withAmount)
                    mutable.value = state.value.copy(coupons = coupons,
                        selected = selectedId?.let { id -> coupons.firstOrNull { it.text("id") == id } },
                        error = if (selectedId != null && coupons.none { it.text("id") == selectedId }) "coupon_not_found" else null)
                }
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) {
                if (generation == epoch && visit == revision) {
                    // Invalidate stale offers after any failed refresh: never claim from old eligibility.
                    mutable.value = state.value.copy(preview = null, selected = null, coupons = emptyList(), error = errorCode(e))
                    if (e is ApiException && e.status == 401) unauthorized()
                }
            } finally {
                if (generation == epoch && visit == revision) mutable.value = state.value.copy(loading = false)
            }
        }
    }
    fun claim() {
        val shown = state.value
        val auth = token ?: return
        val code = shown.code ?: return
        if (shown.claiming || shown.loading || shown.uncertain || shown.preview?.flag("claimable") != true || shown.preview.obj("coupon").isNotEmpty()) return
        val generation = epoch
        val api = client(origin, auth)
        mutable.value = shown.copy(claiming = true, error = null)
        unknown.add(code)
        mutation = scope.launch {
            try {
                val coupon = api.call("POST", "/v1/me/coupons/$code/claim").jsonObject
                if (generation != epoch) return@launch
                unknown.remove(code)
                val current = state.value
                mutable.value = current.copy(coupons = (listOf(coupon) + current.coupons).distinctBy { it.text("id") },
                    preview = if (current.code == code) JsonObject(shown.preview!! + ("coupon" to coupon)) else current.preview,
                    uncertain = false)
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) {
                if (generation != epoch) return@launch
                // A response may be lost after commit, including a 5xx. Only GET resolves it.
                val ambiguous = e !is ApiException || e.status >= 500
                if (!ambiguous) unknown.remove(code)
                mutable.value = state.value.copy(error = errorCode(e), uncertain = ambiguous, preview = null)
                if (e is ApiException && e.status == 401) unauthorized()
            } finally {
                if (generation == epoch) mutable.value = state.value.copy(claiming = false,
                    uncertain = state.value.code in unknown)
            }
        }
    }
    private fun errorCode(error: Exception) = (error as? ApiException)?.let { if (it.status == 401) "unauthorized" else if (it.status >= 500) "network_error" else it.code.ifBlank { "network_error" } } ?: "network_error"
}
