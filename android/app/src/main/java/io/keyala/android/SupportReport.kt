package io.keyala.android

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import androidx.core.net.toUri
import android.os.Build
import android.widget.Toast
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.material3.Text as Label
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.serialization.json.JsonObject
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter

private const val address = "support@keyala.io"

// Only retain fixed categories and a validated Keyala record ID, never the request or raw error.
internal class ReportContext(status: String? = null, error: String? = null, id: String? = null) {
    val requestID = id?.takeIf { Regex("req_[A-Za-z0-9_-]{16}").matches(it) }
    private val category = listOfNotNull(
        listOf("failed", "expired", "uncertain", "denied", "completed").find { it == status },
        listOf("no_key", "upstream_error", "upstream_unreachable", "keyala_uncertain", "network_error",
            "invalid_key", "invalid_link", "coupon_expired", "coupon_not_found", "invalid_response",
            "unauthorized", "http_400", "http_401", "http_403", "http_404", "http_409", "http_429", "http_500", "http_503",
            "http_402", "http_422", "http_502", "http_504", "trust_not_allowed", "coupon_revoked",
            "invalid_server", "logout_unconfirmed", "error_generic", "no_credentials", "request_in_flight",
            "coupon_exhausted", "coupon_claim_limit", "coupon_model_not_allowed", "coupon_policy_required")
            .find { it == error }
    ).joinToString("/").ifBlank { "general" }

    fun diagnostics(server: String, device: String, language: String, time: ZonedDateTime): String {
        val environment = when (server) {
            "https://app.keyala.io" -> "production"
            "https://staging.keyala.io" -> "staging"
            else -> "custom"
        }
        return listOf("Keyala ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE}) / $environment",
            "$device / $language", time.format(DateTimeFormatter.ISO_OFFSET_DATE_TIME), category).joinToString("\n")
    }

    fun body(notes: String, diagnostics: String?, includeID: Boolean) =
        listOfNotNull(notes.takeIf { it.isNotBlank() }, diagnostics, requestID?.takeIf { includeID }).joinToString("\n\n")
}

@Composable
internal fun ReportButton(vm: KeyalaViewModel, request: JsonObject? = null, stay: () -> Unit = {}) {
    var report by remember(request?.text("id")) { mutableStateOf<ReportContext?>(null) }
    TextButton(onClick = {
        stay()
        report = ReportContext(request?.text("status"), request?.text("error"), request?.text("id"))
    }) { Label(stringResource(R.string.report_problem)) }
    report?.let { SupportReport(it, vm.server.value) { report = null } }
}

@Composable
private fun ReportToggle(title: String, checked: Boolean, change: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(checked, role = Role.Checkbox, onValueChange = change),
        verticalAlignment = Alignment.CenterVertically) {
        Checkbox(checked, onCheckedChange = null)
        Label(title, Modifier.padding(start = 12.dp))
    }
}

@Composable
internal fun SupportReport(report: ReportContext, server: String, close: () -> Unit) {
    val context = LocalContext.current
    val language = LocalConfiguration.current.locales[0].toLanguageTag()
    val snapshot = remember(report) {
        report.diagnostics(server, "Android ${Build.VERSION.RELEASE} / ${Build.MODEL}", language, ZonedDateTime.now().withNano(0))
    }
    val fields = listOf(R.string.report_steps, R.string.report_expected, R.string.report_actual).map { stringResource(it) }
    val values = remember(report) { mutableStateListOf("", "", "") }
    var details by remember(report) { mutableStateOf(false) }
    var includeID by remember(report) { mutableStateOf(false) }
    val notes = fields.mapIndexedNotNull { i, name -> values[i].takeIf { it.isNotBlank() }?.let { "$name\n$it" } }.joinToString("\n\n")
    val body = report.body(notes, snapshot.takeIf { details }, includeID)

    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false, dismissOnBackPress = notes.isEmpty())) {
        Surface(Modifier.fillMaxSize()) {
            Column(Modifier.safeDrawingPadding().imePadding().verticalScroll(rememberScrollState()).padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)) {
                TextButton(onClick = close) { Label(t(Text.Cancel)) }
                Label(stringResource(R.string.report_problem), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall)
                Hint(stringResource(R.string.report_warning))
                fields.forEachIndexed { i, name ->
                    OutlinedTextField(values[i], { values[i] = it }, Modifier.fillMaxWidth(), label = { Label(name) })
                }
                ReportToggle(stringResource(R.string.report_details), details) { details = it }
                Hint(stringResource(R.string.report_explain))
                if (report.requestID != null) ReportToggle(stringResource(R.string.report_id), includeID) { includeID = it }
                Receipt {
                    Label(stringResource(R.string.report_preview), Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge)
                    Label(address)
                    if (body.isNotEmpty()) Label(body)
                }
                Hint(stringResource(R.string.report_image))
                Button(onClick = { composeMail(context, body) }, enabled = body.isNotEmpty()) { Label(stringResource(R.string.report_mail)) }
                Hint(stringResource(R.string.report_fallback))
                OutlinedButton(onClick = { copyReport(context, body) }, enabled = body.isNotEmpty()) { Label(stringResource(R.string.report_copy)) }
                OutlinedButton(onClick = { copyReport(context, address) }) { Label(stringResource(R.string.report_address)) }
            }
        }
    }
}

private fun composeMail(context: Context, body: String) {
    val draft = Intent(Intent.ACTION_SEND).apply {
        type = "text/plain"
        selector = Intent(Intent.ACTION_SENDTO, "mailto:$address".toUri())
        putExtra(Intent.EXTRA_EMAIL, arrayOf(address))
        putExtra(Intent.EXTRA_SUBJECT, "Keyala support")
        putExtra(Intent.EXTRA_TEXT, body)
    }
    try {
        context.startActivity(draft)
    } catch (_: RuntimeException) {
        Toast.makeText(context, R.string.report_unavailable, Toast.LENGTH_LONG).show()
    }
}

private fun copyReport(context: Context, value: String) {
    val clip = ClipData.newPlainText("Keyala", value)
    clip.description.extras = android.os.PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
    context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(clip)
    if (Build.VERSION.SDK_INT < 33) Toast.makeText(context, R.string.report_copied, Toast.LENGTH_SHORT).show()
}
