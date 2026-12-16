package io.keyala.android

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.*

@Serializable
internal data class ProviderList(
    val order: List<String> = defaults,
    val hidden: Set<String> = emptySet(),
    val sort: Int = 0,
    val concealed: Set<String> = emptySet(),
) {
    companion object { val defaults = listOf("openai", "anthropic", "openrouter") }

    fun visible(keyed: Set<String>) = (order + defaults + keyed.sorted()).distinct()
        .filter { it.isNotBlank() && (it !in hidden || it in keyed) }

    fun add(id: String) = copy(order = (order + id).distinct(), hidden = hidden - id)
    fun hide(id: String, keyed: Set<String>) = if (id in keyed) this else copy(hidden = hidden + id)
    fun moveVisible(rows: List<String>, index: Int, offset: Int): ProviderList {
        val reordered = rows.toMutableList()
        java.util.Collections.swap(reordered, index, index + offset)
        return copy(order = reordered + order.filterNot { it in rows })
    }
    fun move(id: String, offset: Int, keyed: Set<String>): ProviderList {
        val rows = visible(keyed).toMutableList()
        val index = rows.indexOf(id)
        if (index < 0 || index + offset !in rows.indices) return this
        java.util.Collections.swap(rows, index, index + offset)
        return copy(order = rows + order.filterNot { it in rows })
    }
}

internal fun List<JsonObject>.vendors() = map { it.text("vendor") }.toSet()

internal data class ProviderRemoval(
    val vendor: String, val title: String, val reviewed: List<JsonObject>, val revision: Int,
) {
    fun confirms(input: String) = title.isNotBlank() && title.equals(input.trim(), ignoreCase = true)

    // Allow already deleted keys after a partial failure. A rotation requires fresh consent.
    fun accepts(current: List<JsonObject>): Boolean = current.filter { it.text("vendor") == vendor }.all { key ->
        reviewed.any { it.text("vendor") == vendor && it.text("id") == key.text("id") &&
            it.text("key_version") == key.text("key_version") && keyLabel(it) == keyLabel(key) }
    }

    suspend fun execute(
        input: String, currentRevision: () -> Int, verify: suspend () -> Boolean,
        fetch: suspend () -> JsonElement, delete: suspend (String) -> Unit, publish: (List<JsonObject>) -> Unit,
    ): Boolean {
        suspend fun checkSession() {
            currentCoroutineContext().ensureActive()
            if (currentRevision() != revision) throw kotlinx.coroutines.CancellationException()
        }
        suspend fun reload(): List<JsonObject> {
            checkSession()
            val rows = fetch().jsonArray.map { it.jsonObject }
            checkSession()
            require(rows.all { it.text("vendor").isNotBlank() && it.text("status") == "active" &&
                it.text("id").matches(Regex("[A-Za-z0-9_-]+")) && (it.text("key_version").toLongOrNull() ?: 0) > 0 })
            require(rows.distinctBy { it.text("id") }.size == rows.size)
            publish(rows)
            return rows.filter { it.text("vendor") == vendor }
        }
        checkSession()
        if (!confirms(input) || reviewed.isEmpty() || !verify()) return false
        val pending = reload()
        if (!accepts(pending)) return false
        for (key in pending) {
            checkSession()
            delete(key.text("id"))
            checkSession()
        }
        return reload().isEmpty()
    }
}
