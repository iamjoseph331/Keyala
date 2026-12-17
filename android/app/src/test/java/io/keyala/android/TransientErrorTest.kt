package io.keyala.android

import java.io.IOException
import org.junit.Assert.*
import org.junit.Test

class TransientErrorTest {
    @Test fun onlyEdgeAndNetworkFailuresAreTransient() {
        assertTrue(isTransient(ApiException(502, "http_502", "")))
        assertTrue(isTransient(ApiException(504, "http_504", "")))
        assertTrue(isTransient(IOException("reset")))
        assertFalse(isTransient(ApiException(500, "internal", "")))
        assertFalse(isTransient(ApiException(401, "unauthorized", "")))
        assertFalse(isTransient(IllegalStateException()))
    }
}
