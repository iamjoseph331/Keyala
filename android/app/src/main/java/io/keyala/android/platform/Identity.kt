package io.keyala.android.platform

import android.app.Activity
import android.app.KeyguardManager
import android.os.Build
import androidx.activity.result.contract.ActivityResultContracts
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.credentials.CreatePublicKeyCredentialRequest
import androidx.credentials.CreatePublicKeyCredentialResponse
import androidx.credentials.CredentialManager
import androidx.credentials.CustomCredential
import androidx.credentials.GetCredentialRequest
import androidx.credentials.GetPublicKeyCredentialOption
import androidx.credentials.PublicKeyCredential
import androidx.fragment.app.FragmentActivity
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import com.google.android.libraries.identity.googleid.GoogleIdTokenCredential
import io.keyala.android.BuildConfig
import io.keyala.android.R
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.json.*
import java.net.URI
import kotlin.coroutines.resume

class Identity(private val activity: FragmentActivity) {
    private val credentials = CredentialManager.create(activity)
    suspend fun google(): String {
        check(BuildConfig.GOOGLE_WEB_CLIENT_ID.isNotBlank()) { "google_not_configured" }
        val option = GetSignInWithGoogleOption.Builder(BuildConfig.GOOGLE_WEB_CLIENT_ID).build()
        val result = credentials.getCredential(activity, GetCredentialRequest(listOf(option))).credential
        check(result is CustomCredential && result.type == GoogleIdTokenCredential.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL)
        return GoogleIdTokenCredential.createFrom(result.data).idToken
    }
    private fun validateRP(options: JsonObject) {
        val server = URI(SessionVault(activity).server)
        require(server.scheme == "https" && options.getValue("rp_id").jsonPrimitive.content == server.host)
    }
    suspend fun passkey(options: JsonObject): JsonObject {
        validateRP(options)
        val request = buildJsonObject {
            put("challenge", options.getValue("challenge"))
            put("rpId", options.getValue("rp_id"))
            put("userVerification", "required")
            put("timeout", 300000)
        }
        val result = credentials.getCredential(activity, GetCredentialRequest(listOf(
            GetPublicKeyCredentialOption(request.toString())))).credential
        check(result is PublicKeyCredential)
        return proof(options, Json.parseToJsonElement(result.authenticationResponseJson).jsonObject, false)
    }
    suspend fun registerPasskey(options: JsonObject): JsonObject {
        validateRP(options)
        val request = buildJsonObject {
            put("challenge", options.getValue("challenge"))
            putJsonObject("rp") { put("id", options.getValue("rp_id")); put("name", "Keyala") }
            putJsonObject("user") {
                put("id", options.getValue("user_id")); put("name", options.getValue("user_name"))
                put("displayName", options.getValue("user_name"))
            }
            putJsonArray("pubKeyCredParams") { add(buildJsonObject { put("type", "public-key"); put("alg", -7) }) }
            putJsonObject("authenticatorSelection") { put("residentKey", "required"); put("userVerification", "required") }
            putJsonArray("excludeCredentials") {
                options["exclude_credentials"]?.jsonArray?.forEach { id ->
                    add(buildJsonObject { put("id", id); put("type", "public-key") })
                }
            }
            put("attestation", "none"); put("timeout", 300000)
        }
        val result = credentials.createCredential(activity, CreatePublicKeyCredentialRequest(request.toString()))
        check(result is CreatePublicKeyCredentialResponse)
        return proof(options, Json.parseToJsonElement(result.registrationResponseJson).jsonObject, true)
    }
    private fun proof(options: JsonObject, result: JsonObject, registration: Boolean) = buildJsonObject {
        val response = result.getValue("response").jsonObject
        put("challenge_id", options.getValue("challenge_id")); put("credential_id", result.getValue("rawId"))
        put("client_data_json", response.getValue("clientDataJSON"))
        if (registration) put("attestation_object", response.getValue("attestationObject"))
        else {
            put("authenticator_data", response.getValue("authenticatorData")); put("signature", response.getValue("signature"))
            response["userHandle"]?.takeUnless { it == JsonNull }?.let { put("user_handle", it) }
        }
    }
    suspend fun verifyDevice(): Boolean = suspendCancellableCoroutine { continuation ->
        if (Build.VERSION.SDK_INT < 30) {
            val intent = activity.getSystemService(KeyguardManager::class.java)
                .createConfirmDeviceCredentialIntent(activity.getString(R.string.verify_identity), "Keyala")
            if (intent == null) { continuation.resume(false); return@suspendCancellableCoroutine }
            val key = "keyala_unlock_${java.util.UUID.randomUUID()}"
            lateinit var launcher: androidx.activity.result.ActivityResultLauncher<android.content.Intent>
            launcher = activity.activityResultRegistry.register(key, ActivityResultContracts.StartActivityForResult()) { result ->
                launcher.unregister()
                if (continuation.isActive) continuation.resume(result.resultCode == Activity.RESULT_OK)
            }
            continuation.invokeOnCancellation { launcher.unregister() }
            launcher.launch(intent)
            return@suspendCancellableCoroutine
        }
        val prompt = BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                if (continuation.isActive) continuation.resume(true)
            }
            override fun onAuthenticationError(code: Int, message: CharSequence) {
                if (continuation.isActive) continuation.resume(false)
            }
        })
        continuation.invokeOnCancellation { prompt.cancelAuthentication() }
        prompt.authenticate(BiometricPrompt.PromptInfo.Builder().setTitle(activity.getString(R.string.verify_identity))
            .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG or BiometricManager.Authenticators.DEVICE_CREDENTIAL)
            .build())
    }
}
