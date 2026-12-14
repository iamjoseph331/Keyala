package io.keyala.android

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test

class ProviderListTest {
    private fun key(id: String, vendor: String = "openai", version: String = "1") =
        json("id" to id, "vendor" to vendor, "key_version" to version, "status" to "active")
    private val a = key("a")
    private val b = key("b")
    private val other = key("c", "gemini")
    private val selection = ProviderRemoval("openai", "OpenAI", listOf(a, b), 1)

    @Test fun preferencesKeepKeyedProvidersVisible() {
        val empty = emptySet<String>()
        val list = ProviderList().add("xai").move("xai", -1, empty).hide("openai", empty)
        assertEquals(listOf("anthropic", "xai", "openrouter"), list.visible(empty))
        assertEquals("openai", list.visible(setOf("openai")).first())
        assertEquals("openai", list.add("openai").visible(empty).first())
        assertEquals(list, wireJson.decodeFromString<ProviderList>(wireJson.encodeToString(ProviderList.serializer(), list)))
    }

    @Test fun wrongNameOrCancelledAuthenticationCannotFetch() = runTest {
        for (input in listOf("Open", "OpenAI")) {
            assertFalse(selection.execute(input, { 1 }, { assertEquals("OpenAI", input); false },
                { error("fetch") }, { fail() }, {}))
        }
    }

    @Test fun changedSessionAfterAuthenticationStopsBeforeFetch() = runTest {
        var epoch = 1
        try {
            selection.execute("OpenAI", { epoch }, { epoch++; true }, { error("fetch") }, { fail() }, {})
            fail()
        } catch (_: CancellationException) {}
    }

    @Test fun newOrRotatedKeysRequireReview() = runTest {
        for (extra in listOf(key("new"), key("b", version = "2"))) {
            assertFalse(selection.execute("OpenAI", { 1 }, { true }, { JsonArray(listOf(a, extra)) }, { fail() }, {}))
        }
    }

    @Test fun partialFailureDoesNotRetryAndFreshConfirmationSkipsMissingKeys() = runTest {
        val rows = mutableListOf(a, other, b)
        val calls = mutableListOf<String>()
        try {
            selection.execute("OpenAI", { 1 }, { true }, { JsonArray(rows.toList()) }, {
                calls += it
                if (it == "b") throw java.io.IOException()
                rows.remove(a)
            }, {})
            fail()
        } catch (_: java.io.IOException) {}
        assertEquals(listOf("a", "b"), calls)
        assertTrue(selection.execute(" openAI ", { 1 }, { true }, { JsonArray(rows.toList()) },
            { calls += it; rows.remove(b) }, {}))
        assertEquals(listOf("a", "b", "b"), calls)
        assertEquals(listOf(other), rows)
    }

    @Test fun concurrentAdditionPreventsHiding() = runTest {
        var rows = listOf(a)
        assertFalse(selection.execute("OpenAI", { 1 }, { true }, { JsonArray(rows) },
            { rows = listOf(key("new")) }, {}))
    }
}
