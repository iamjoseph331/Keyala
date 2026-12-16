package io.keyala.android

import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.*
import org.junit.Test

class PasskeyAvailabilityTest {
    private val methods = buildJsonObject {
        put("passkeys", true)
        put("passkey_rp_id", "sample.test")
    }

    @Test fun passkeysRequireMatchingSecureOriginAndExplicitSupport() {
        assertTrue(supportedPasskeys("https://sample.test", methods))
        assertFalse(supportedPasskeys("https://other.test", methods))
        assertFalse(supportedPasskeys("http://sample.test", methods))
        assertFalse(supportedPasskeys("http://127.0.0.1:18098", buildJsonObject { put("passkeys", false) }))
        assertFalse(supportedPasskeys("https://sample.test", buildJsonObject {}))
        assertFalse(supportedPasskeys("https://sample.test", buildJsonObject { put("passkeys", true) }))
        assertFalse(supportedPasskeys("https://sample.test", buildJsonObject {
            put("passkeys", false)
            put("passkey_rp_id", "sample.test")
        }))
    }
}

class AppAssociationTest {
    @Test fun credentialsRequireCorrectPackageAndCertificate() {
        val links = kotlinx.serialization.json.Json.parseToJsonElement(
            """[{"relation":["delegate_permission/common.get_login_creds"],
                "target":{"namespace":"android_app","package_name":"sample.app","sha256_cert_fingerprints":["aa:bb"]}}]"""
        ) as kotlinx.serialization.json.JsonArray
        assertTrue(listsCredentialApp(links, "sample.app", setOf("AA:BB")))
        assertFalse(listsCredentialApp(links, "sample.app.staging", setOf("AA:BB")))
        assertFalse(listsCredentialApp(links, "sample.app", setOf("CC:DD")))
    }
}
