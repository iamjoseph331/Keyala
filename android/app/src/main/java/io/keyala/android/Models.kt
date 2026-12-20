package io.keyala.android

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.*
import java.math.BigDecimal
import java.net.URI

val wireJson = Json { ignoreUnknownKeys = true; prettyPrint = true }
@Serializable data class User(val id: String, val email: String, val auth_provider: String, val has_password: Boolean = false, val has_passkey: Boolean = false)
@Serializable data class StoredSession(val session_token: String, val user: User)
fun JsonObject.text(key: String): String = (get(key) as? JsonPrimitive)?.contentOrNull.orEmpty()
fun JsonObject.flag(key: String): Boolean = (get(key) as? JsonPrimitive)?.booleanOrNull == true
fun JsonObject.obj(key: String): JsonObject = get(key) as? JsonObject ?: buildJsonObject {}
fun JsonElement.objects(): List<JsonObject> = (this as? JsonArray)?.mapNotNull { it as? JsonObject }.orEmpty()
fun json(vararg values: Pair<String, String>): JsonObject = buildJsonObject { values.forEach { (k, v) -> put(k, v) } }
fun money(value: JsonElement?): String = (value as? JsonPrimitive)?.contentOrNull?.toBigDecimalOrNull()?.let { "$" + it.setScale(6, java.math.RoundingMode.HALF_UP).stripTrailingZeros().toPlainString() } ?: "—"
internal fun JsonObject.activityTime(zone: java.time.ZoneId = java.time.ZoneId.systemDefault()): java.time.LocalDateTime? =
    runCatching { java.time.Instant.parse(text("created_at")).atZone(zone).toLocalDateTime().withNano(0).withSecond(0) }.getOrNull()

internal fun JsonObject.actualAmount(): String? {
    val actual = this["actual_usd"]?.takeUnless { it == JsonNull }
    if (text("status") == "expired" && (actual == null || decimal("actual_usd")?.signum() == 0)) return "$0.00"
    return actual?.let(::money)
}

fun canonicalOrigin(raw: String, debug: Boolean): String {
    val uri = URI(raw.trim())
    require(uri.scheme == "https" || (debug && uri.scheme == "http" && uri.host in listOf("localhost", "127.0.0.1", "::1", "[::1]", "10.0.2.2"))) { "https_required" }
    require(!uri.host.isNullOrBlank() && uri.rawUserInfo == null && uri.rawQuery == null && uri.rawFragment == null && (uri.rawPath.isNullOrEmpty() || uri.rawPath == "/")) { "invalid_server" }
    require(uri.port == -1 || uri.port in 1..65535) { "invalid_server" }
    val host = uri.host.lowercase().let { if (it.contains(':') && !it.startsWith('[')) "[$it]" else it }
    val port = if (uri.port == -1 || uri.port == (if (uri.scheme == "https") 443 else 80)) "" else ":${uri.port}"
    return "${uri.scheme}://$host$port"
}
internal fun editedPairingCode(value: String, server: String): String {
    var raw = value.trim()
    if (raw.startsWith("KY-", ignoreCase = true)) {
        val rest = raw.drop(3).trim()
        if ("://" in rest || rest.startsWith("KY-", true) || rest.startsWith("KC-")) raw = rest
    }
    if ("://" in raw) return reviewLink(raw, server)?.takeIf { it.kind == "connect" }?.id ?: raw
    val compact = raw.filterNot(Char::isWhitespace)
    return if (compact.startsWith("KC-")) compact else compact.uppercase()
}

internal fun unreadCount(rows: List<JsonObject>, opened: Set<String>) =
    rows.count { it.text("status") == "pending" && it.text("id") !in opened }

internal fun unreadLabel(count: Int) = when {
    count <= 0 -> null
    count > 99 -> "99+"
    else -> count.toString()
}

fun pairingCode(raw: String): String? = raw.trim().uppercase(java.util.Locale.ROOT).takeIf {
    Regex("KY-([A-Z0-9]{4}|[A-Z0-9]{8})").matches(it)
}
fun providerTitle(vendor: String): String = when (vendor) {
    "gemini" -> "Google Gemini"
    "openai" -> "OpenAI"
    "anthropic" -> "Anthropic"
    "openrouter" -> "OpenRouter"
    "elevenlabs" -> "ElevenLabs"
    else -> vendor
}
fun JsonObject.isAgent() = text("kind") == "agent"
fun JsonObject.isAgentRequest() = text("grant_kind") == "agent"
fun JsonObject.requestAllowsTrust() = text("grant_kind") == "app"
fun JsonObject.agentEndMinutes(now: java.time.Instant): Long? = runCatching {
    java.time.Duration.between(now, java.time.Instant.parse(obj("policy").text("expires_at"))).seconds.let {
        if (it <= 0) 0 else (it + 59) / 60
    }
}.getOrNull()
fun JsonObject.agentEndHours(now: java.time.Instant): Long? = runCatching {
    java.time.Duration.between(now, java.time.Instant.parse(obj("policy").text("expires_at"))).toHours().coerceAtLeast(0)
}.getOrNull()
data class ReviewLink(val kind: String, val id: String)
fun reviewLink(raw: String, server: String): ReviewLink? = runCatching {
    val uri = URI(raw.trim())
    require(uri.rawPath == uri.path && uri.rawUserInfo == null && uri.rawFragment == null && uri.rawQuery == null && (uri.scheme != "keyala" || uri.port == -1))
    val parts = if (uri.scheme.equals("keyala", ignoreCase = true)) listOf(uri.host.orEmpty().lowercase()) + uri.path.orEmpty().trim('/').split('/') else {
        require(uri.scheme == "https" && canonicalOrigin("${uri.scheme}://${uri.rawAuthority}", false) == server)
        uri.path.orEmpty().trim('/').split('/')
    }
    require(parts.firstOrNull() != "connect" || !uri.path.orEmpty().endsWith("/"))
    require(parts.size == 2 && parts[0] in listOf("connect", "enroll", "login"))
    require(Regex("[A-Za-z0-9_-]{1,128}").matches(parts[1]))
    ReviewLink(parts[0], if (parts[0] == "connect") pairingCode(parts[1]) ?: error("invalid_link") else parts[1])
}.getOrNull()
fun policy(mode: String, amount: String): JsonObject = buildJsonObject {
    require(mode in listOf("ask", "count", "budget", "trust"))
    put("mode", mode)
    if (mode != "ask") {
        val number = amount.toBigDecimalOrNull() ?: error("invalid_amount")
        require(number > BigDecimal.ZERO && number <= BigDecimal("1000000")) { "invalid_amount" }
        when (mode) {
            "count" -> { require(number.stripTrailingZeros().scale() <= 0) { "invalid_amount" }; put("remaining_count", number.intValueExact()) }
            "budget" -> put("remaining_usd", JsonPrimitive(number))
            "trust" -> put("alert_usd_per_day", JsonPrimitive(number))
        }
    }
}

/** A fresh visit gets a new revision even when it selects the same object again. */
class ReviewSelection<T> {
    var value: T? = null
        private set
    var revision = 0
        private set
    fun select(value: T?): Int { this.value = value; return ++revision }
    fun matches(value: T, revision: Int) = this.value == value && this.revision == revision
}

internal fun JsonObject.alternativeKeys(): List<JsonObject> {
    if (text("kind") != "app" || get("coupon") !is JsonObject || get("coupon_auto_applied") != JsonPrimitive(true)) return emptyList()
    val vendor = text("key_billing_vendor").ifBlank { billingVendor() }
    return get("keys")?.objects().orEmpty().filter {
        it.text("vendor") == vendor && it.text("id").isNotBlank() && it.text("status") in setOf("", "active")
    }
}

internal fun JsonObject.connectApproval(policy: JsonObject, billing: String, keyId: String?): JsonObject {
    val coupon = get("coupon") as? JsonObject
    return buildJsonObject {
        put("policy", policy)
        put("billing_vendor", billing)
        if (keyId != null) {
            require(coupon == null || alternativeKeys().any { it.text("id") == keyId && it.text("vendor") == billing })
            put("key_id", keyId)
        } else if (coupon != null) {
            put("coupon_batch_id", coupon.text("batch_id").also { require(it.isNotBlank()) })
        }
    }
}
