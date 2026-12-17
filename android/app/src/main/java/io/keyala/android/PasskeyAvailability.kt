package io.keyala.android

import android.content.Context
import android.content.pm.PackageManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*
import okhttp3.Request
import java.net.URI
import java.security.MessageDigest

internal fun supportsPasswordSignIn(origin: String, methods: JsonObject): Boolean {
    if ("password" in methods) return methods["password"] == JsonPrimitive(true)
    // Current hosted servers still omit the flag. Keep local debug testing available.
    return methods.isNotEmpty() && (origin == "https://app.keyala.io" ||
        origin == "https://staging.keyala.io" || origin == "https://keyala-review.onrender.com" ||
        (BuildConfig.DEBUG && origin.startsWith("http://10.0.2.2:")))
}

internal fun supportedPasskeys(origin: String, methods: JsonObject): Boolean {
    val server = runCatching { URI(origin) }.getOrNull() ?: return false
    return server.scheme == "https" && methods.flag("passkeys") &&
        server.host != null && server.host == methods.text("passkey_rp_id")
}

internal fun listsCredentialApp(links: JsonArray, name: String, fingerprints: Set<String>): Boolean =
    links.objects().any { entry ->
        val target = entry.obj("target")
        target.text("namespace") == "android_app" && target.text("package_name") == name &&
            (entry["relation"] as? JsonArray)?.contains(JsonPrimitive("delegate_permission/common.get_login_creds")) == true &&
            (target["sha256_cert_fingerprints"] as? JsonArray)?.any {
                (it as? JsonPrimitive)?.content?.uppercase() in fingerprints
            } == true
    }

// Explain a missing Android association before asking for account credentials.
// Credential Manager and the server still verify every registration and assertion.
internal suspend fun checkPasskeyAssociation(context: Context, origin: String) = withContext(Dispatchers.IO) {
    val pkg = context.packageName
    val signatures = context.packageManager.getPackageInfo(pkg, PackageManager.GET_SIGNING_CERTIFICATES)
        .signingInfo?.apkContentsSigners.orEmpty()
    val hashes = signatures.map { signature ->
        MessageDigest.getInstance("SHA-256").digest(signature.toByteArray()).joinToString(":") { "%02X".format(it) }
    }.toSet()
    val request = Request.Builder().url("$origin/.well-known/assetlinks.json").build()
    ApiClient.client.newCall(request).execute().use { response ->
        if (response.code == 404) error("passkey_association")
        if (!response.isSuccessful) throw java.io.IOException("Association unavailable")
        val body = response.peekBody(256 * 1024L).string()
        val links = runCatching { wireJson.parseToJsonElement(body).jsonArray }.getOrNull()
        if (links != null && links.none { it is JsonObject && "include" in it } &&
            !listsCredentialApp(links, pkg, hashes)) error("passkey_association")
    }
}
