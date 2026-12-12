package io.keyala.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AgentPolicyErrorTest {
    @Test fun keepsServerMessagesForTheTwoPolicyErrors() {
        for (code in listOf("trust_not_allowed", "policy_not_allowed_yet")) {
            val encoded = encodeAgentPolicyError(code, " Choose an allowed policy. ")
            assertEquals(AgentPolicyError(code, "Choose an allowed policy."), parseAgentPolicyError(encoded!!))
        }
    }

    @Test fun emptyMessagesFallBackToTheLocalizedCode() {
        assertNull(encodeAgentPolicyError("trust_not_allowed", "  "))
        assertNull(parseAgentPolicyError("trust_not_allowed\n  "))
        assertNull(parseAgentPolicyError("trust_not_allowed"))
    }

    @Test fun unrelatedErrorsNeverExposeRawMessages() {
        assertNull(encodeAgentPolicyError("invalid_key", "Sensitive provider detail"))
        assertNull(parseAgentPolicyError("invalid_key\nSensitive provider detail"))
    }
}
