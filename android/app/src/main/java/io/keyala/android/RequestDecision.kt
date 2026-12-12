package io.keyala.android

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.serialization.json.JsonObject

/** Revalidates the selected, pending request after device verification has completed. */
internal suspend fun requestDecisionRequestAfterVerification(
    id: String,
    approve: Boolean,
    verify: suspend () -> Boolean,
    stillCurrent: () -> Boolean,
    latestRequest: () -> JsonObject?,
): JsonObject? {
    if (approve && !verify()) return null
    currentCoroutineContext().ensureActive()
    if (!stillCurrent()) return null
    return latestRequest()?.takeIf { it.text("id") == id && it.text("status") == "pending" }
}
