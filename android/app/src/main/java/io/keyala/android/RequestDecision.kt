package io.keyala.android

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.serialization.json.JsonObject
import java.time.Instant

internal fun JsonObject.decisionChangeError(): String = when {
    text("status") == "expired" -> "request_expired"
    this["coupon"] is JsonObject -> "request_changed"
    else -> "request_updated"
}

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

/** Fetches reviewed state again after device auth and blocks mutations if the consent snapshot changed. */
internal suspend fun requestDecisionSnapshotAfterVerification(
    reviewedRequest: JsonObject,
    expectedSessionEpoch: Long,
    currentSessionEpoch: () -> Long,
    approve: Boolean,
    verify: suspend () -> Boolean,
    stillCurrent: () -> Boolean,
    latestRequest: suspend () -> JsonObject?,
    latestAgentGrant: suspend (String) -> JsonObject?,
    now: () -> Instant = Instant::now,
    onChanged: (JsonObject) -> Unit = {},
): JsonObject? {
    val id = reviewedRequest.text("id")
    if (id.isBlank() || reviewedRequest.text("status") != "pending") return null
    if (approve && reviewedRequest.text("grant_kind") != "app" && !reviewedRequest.agentRequestHasPayload()) return null
    if (approve && !verify()) return null
    currentCoroutineContext().ensureActive()
    if (currentSessionEpoch() != expectedSessionEpoch || !stillCurrent()) return null

    val reviewedAgent = reviewedRequest.isAgentRequest()
    val grant = if (approve && reviewedAgent) {
        val grantId = reviewedRequest.text("grant_id")
        if (grantId.isBlank()) return null
        latestAgentGrant(grantId) ?: return null
    } else null
    currentCoroutineContext().ensureActive()
    if (currentSessionEpoch() != expectedSessionEpoch || !stillCurrent()) return null

    // Load the request last so status, estimate, model and payload are the freshest state before POST.
    val latest = latestRequest() ?: return null
    currentCoroutineContext().ensureActive()
    if (currentSessionEpoch() != expectedSessionEpoch || !stillCurrent()) return null
    if (!sameAgentDecisionSnapshot(reviewedRequest, latest)) {
        if (latest.text("id") == id) onChanged(latest)
        return null
    }
    if (approve && reviewedAgent && (grant == null || grant.text("id") != reviewedRequest.text("grant_id") || !agentGrantActive(grant, now()))) return null
    return latest
}

private fun sameAgentDecisionSnapshot(reviewed: JsonObject, latest: JsonObject): Boolean =
    latest.text("id") == reviewed.text("id") && latest.text("status") == "pending" &&
        latest.text("grant_id") == reviewed.text("grant_id") && latest.text("grant_kind") == reviewed.text("grant_kind") &&
        latest.text("vendor") == reviewed.text("vendor") && latest.text("model") == reviewed.text("model") &&
        latest["estimated_usd"] == reviewed["estimated_usd"] && latest["payload"] == reviewed["payload"] &&
        latest["coupon"] == reviewed["coupon"] && latest["billing_vendor"] == reviewed["billing_vendor"] &&
        latest["purged"] == reviewed["purged"] && latest["client_label"] == reviewed["client_label"]
