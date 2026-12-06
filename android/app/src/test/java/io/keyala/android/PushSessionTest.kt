package io.keyala.android

import io.keyala.android.platform.pushSessionMatches
import org.junit.Assert.*
import org.junit.Test
import java.security.MessageDigest
import java.util.Base64

class PushSessionTest {
    @Test fun queuedPushFromAnOldAccountOrServerIsIgnored() {
        val old = StoredSession("FAKE_SESSION_A", User("a", "a@example.invalid", "google"))
        val current = old.copy(session_token = "FAKE_SESSION_B", user = old.user.copy(id = "b"))
        val tag = Base64.getUrlEncoder().withoutPadding().encodeToString(
            MessageDigest.getInstance("SHA-256").digest(old.session_token.toByteArray()))
        assertTrue(pushSessionMatches(old, tag))
        assertFalse(pushSessionMatches(current, tag))
        assertFalse(pushSessionMatches(null, tag))
        assertFalse(pushSessionMatches(current, null))
        assertFalse(pushSessionMatches(current, "malformed"))
    }
}
