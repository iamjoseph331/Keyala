package io.keyala.android

internal data class AgentPolicyError(val code: String, val message: String)

private val agentPolicyErrorCodes = setOf("trust_not_allowed", "policy_not_allowed_yet")

/** Encodes only the two policy errors whose server-authored explanation should be shown. */
internal fun encodeAgentPolicyError(code: String, message: String?): String? {
    if (code !in agentPolicyErrorCodes) return null
    val detail = message?.trim()?.takeIf(String::isNotEmpty) ?: return null
    return "$code\n$detail"
}

/** Parses the scoped error form; arbitrary errors never expose their raw message in the UI. */
internal fun parseAgentPolicyError(value: String): AgentPolicyError? {
    val separator = value.indexOf('\n')
    if (separator <= 0) return null
    val code = value.substring(0, separator)
    if (code !in agentPolicyErrorCodes) return null
    val message = value.substring(separator + 1).trim().takeIf(String::isNotEmpty) ?: return null
    return AgentPolicyError(code, message)
}
