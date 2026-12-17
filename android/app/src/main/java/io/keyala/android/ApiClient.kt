package io.keyala.android

import kotlinx.coroutines.*
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.serialization.json.*
import okhttp3.*
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

class ApiException(val status: Int, val code: String, message: String) : IOException(message)

internal fun isTransient(e: Exception) = if (e is ApiException) e.status in 502..504 else e is IOException
class ApiClient(origin: String, private val token: String? = null, private val http: OkHttpClient = client) {
    val origin = canonicalOrigin(origin, BuildConfig.DEBUG)
    suspend fun call(method: String, path: String, body: JsonObject? = null): JsonElement {
        require(path.startsWith("/v1/") && !path.substringBefore('?').contains("..") && !path.contains("#") && !path.contains("\\"))
        val request = Request.Builder().url(origin + path).header("Accept", "application/json")
        token?.let { request.header("Authorization", "Bearer $it") }
        request.method(method, if (method in listOf("POST", "PUT", "PATCH")) (body ?: buildJsonObject {}).toString().toRequestBody("application/json".toMediaType()) else null)
        return suspendCancellableCoroutine { continuation ->
            val call = http.newCall(request.build())
            continuation.invokeOnCancellation { call.cancel() }
            call.enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) { if (continuation.isActive) continuation.resumeWithException(e) }
                override fun onResponse(call: Call, response: Response) {
                    response.use {
                        try {
                            val raw = it.body?.string().orEmpty()
                            val value = if (raw.isBlank()) JsonNull else runCatching { wireJson.parseToJsonElement(raw) }.getOrElse { error -> if (it.isSuccessful) throw error else JsonNull }
                            if (!it.isSuccessful) {
                                val err = (value as? JsonObject)?.obj("error")
                                throw ApiException(it.code, err?.text("type").orEmpty(), err?.text("message").orEmpty().ifBlank { "HTTP ${it.code}" })
                            }
                            if (continuation.isActive) continuation.resume(value)
                        } catch (e: Exception) { if (continuation.isActive) continuation.resumeWithException(e) }
                    }
                }
            })
        }
    }
    suspend fun download(path: String, mime: String): ByteArray {
        require(Regex("/v1/me/statements/[A-Za-z0-9_-]+/files/(pdf|csv)").matches(path))
        val request = Request.Builder().url(origin + path).header("Accept", mime)
        token?.let { request.header("Authorization", "Bearer $it") }
        return suspendCancellableCoroutine { continuation ->
            val call = http.newCall(request.build())
            continuation.invokeOnCancellation { call.cancel() }
            call.enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) {
                    if (continuation.isActive) continuation.resumeWithException(e)
                }
                override fun onResponse(call: Call, response: Response) {
                    response.use {
                        try {
                            if (!it.isSuccessful) throw ApiException(it.code, "", "HTTP ${it.code}")
                            val body = it.body ?: throw IOException("Missing file")
                            if (body.contentType()?.let { type -> "${type.type}/${type.subtype}" } != mime) {
                                throw IOException("Unexpected file type")
                            }
                            val bytes = body.bytes()
                            if (continuation.isActive) continuation.resume(bytes)
                        } catch (e: Exception) {
                            if (continuation.isActive) continuation.resumeWithException(e)
                        }
                    }
                }
            })
        }
    }
    fun events() = callbackFlow {
        val builder = Request.Builder().url("$origin/v1/me/events").header("Accept", "text/event-stream")
        token?.let { builder.header("Authorization", "Bearer $it") }
        val call = streamClient.newCall(builder.build())
        call.enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) { close(e) }
            override fun onResponse(call: Call, response: Response) {
                response.use {
                    if (!it.isSuccessful) { close(IOException("SSE ${it.code}")); return }
                    try {
                        val source = it.body?.source() ?: throw IOException("Empty SSE")
                        while (!source.exhausted()) {
                            val line = source.readUtf8Line() ?: break
                            if (line.startsWith("data:")) trySend(Unit)
                        }
                        close()
                    } catch (e: IOException) { close(e) }
                }
            }
        })
        awaitClose { call.cancel() }
    }
    companion object {
        val client = OkHttpClient.Builder().retryOnConnectionFailure(false).followRedirects(false).followSslRedirects(false).connectTimeout(20, TimeUnit.SECONDS).readTimeout(40, TimeUnit.SECONDS).build()
        private val streamClient = client.newBuilder().readTimeout(0, TimeUnit.SECONDS).build()
    }
}
