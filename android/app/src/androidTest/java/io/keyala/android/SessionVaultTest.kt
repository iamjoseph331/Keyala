package io.keyala.android

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.keyala.android.platform.SessionVault
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class SessionVaultTest {
    @Test fun keystoreSessionsPersistEncryptedAndStayBoundToOrigin() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val originA = "https://vault-a.invalid"
        val originB = "https://vault-b.invalid"
        val a = StoredSession("FAKE_SESSION_ONLY_A", User("user_a", "a@example.invalid", "google"))
        val b = StoredSession("FAKE_SESSION_ONLY_B", User("user_b", "b@example.invalid", "google"))
        val vault = SessionVault(context)
        try {
            vault.save(originA, a); vault.save(originB, b)
            assertEquals(a, SessionVault(context).load(originA))
            assertEquals(b, vault.load(originB))
            assertNull(vault.load("https://vault-c.invalid"))
            val files = File(context.noBackupFilesDir, "sessions").listFiles()!!.filter { it.isFile }
            assertTrue(files.isNotEmpty())
            files.forEach { file ->
                val text = file.readBytes().toString(Charsets.ISO_8859_1)
                assertFalse(text.contains("FAKE_SESSION_ONLY"))
                assertFalse(text.contains("example.invalid"))
            }
            fun location(origin: String) = File(context.noBackupFilesDir, "sessions/" +
                java.security.MessageDigest.getInstance("SHA-256").digest(origin.toByteArray()).joinToString("") { "%02x".format(it) })
            location(originA).copyTo(location(originB), overwrite = true)
            assertNull("Ciphertext copied to another origin must fail authentication", vault.load(originB))
            assertEquals(a, vault.load(originA))
            vault.save(originB, b)
            vault.clear(originA)
            assertNull(vault.load(originA))
            assertEquals(b, vault.load(originB))
        } finally { vault.clear(originA); vault.clear(originB) }
    }
}
