package io.keyala.android.platform

import io.keyala.android.StoredSession
import java.security.MessageDigest
import java.util.Base64

/** A queued push must belong to the currently selected account and server session. */
fun pushSessionMatches(session: StoredSession?, tag: String?): Boolean {
    if (session == null || tag == null) return false
    val expected = Base64.getUrlEncoder().withoutPadding().encodeToString(
        MessageDigest.getInstance("SHA-256").digest(session.session_token.toByteArray()))
    return MessageDigest.isEqual(expected.toByteArray(), tag.toByteArray())
}
