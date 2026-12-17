package io.keyala.android

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.clickable
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.Alignment
import androidx.compose.material3.Text
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.time.LocalDate
import java.time.ZoneOffset

private const val statementRoot = "/v1/me/statements"

internal fun statementBody(
    period: WalletPeriod, scope: WalletScope, appIds: Set<String>, csv: Boolean,
    language: String, granularity: String, label: String,
): JsonObject = buildJsonObject {
    require(appIds.isNotEmpty() && appIds.none(String::isBlank))
    putJsonObject("period") { put("from", period.from.toString()); put("to", period.to.toString()) }
    putJsonObject("scope") { put("type", scope.type); put("id", scope.id?.let(::JsonPrimitive) ?: JsonNull) }
    putJsonArray("app_ids") { appIds.sorted().forEach { add(it) } }
    putJsonArray("formats") { add("pdf"); if (csv) add("csv") }
    put("language", language)
    put("granularity", granularity)
    if (label.isNotBlank()) put("user_label", label.trim())
}

@Composable internal fun StatementScreen(vm: KeyalaViewModel, walletScope: WalletScope, back: () -> Unit, snackbar: SnackbarHostState, scroll: ScrollState) {
    val busy by vm.busy.collectAsStateWithLifecycle()
    val refreshAll by vm.walletRefresh.collectAsStateWithLifecycle()
    var compose by remember { mutableStateOf(false) }
    var detail by remember { mutableStateOf<JsonObject?>(null) }
    var history by remember { mutableStateOf<List<JsonObject>>(emptyList()) }
    var next by remember { mutableStateOf<String?>(null) }
    var loaded by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf(false) }
    var refresh by remember { mutableIntStateOf(0) }
    var cursor by remember { mutableStateOf<String?>(null) }
    val close = { compose = false; detail = null }
    val jobs = rememberCoroutineScope()
    val readyLabel = stringResource(R.string.flow_ready)
    val openLabel = stringResource(R.string.flow_open)
    var info by remember { mutableStateOf(false) }
    LaunchedEffect(compose, detail) { scroll.scrollTo(0) }
    DepthMotion(compose to detail?.text("id"), if (compose || detail != null) close else back)
    LaunchedEffect(refresh, cursor, refreshAll) {
        error = false
        try {
            val result = vm.walletGet(walletPath(statementRoot, "cursor" to cursor)).jsonObject
            val items = result["items"]?.objects().orEmpty()
            history = if (cursor == null) items else (history + items).distinctBy { it.text("id") }
            next = result.text("next_cursor").ifBlank { null }
            loaded = true
        } catch (e: CancellationException) { throw e } catch (_: Exception) { error = true }
    }
    when {
        compose -> {
            FlowTitle(t(Text.NewStatement), close)
            StatementForm(vm, walletScope) { item ->
                compose = false
                jobs.launch {
                    if (snackbar.showSnackbar(readyLabel, openLabel, duration = SnackbarDuration.Short) == SnackbarResult.ActionPerformed) detail = item
                }
                cursor = null
                refresh++
            }
        }
        detail != null -> {
            FlowTitle(t(Text.Statements), close)
            StatementDetail(vm, detail!!) {
                detail = null
                cursor = null
                refresh++
            }
        }
        else -> {
            FlowTitle(t(Text.Statements), back) {
                IconButton(onClick = { info = !info }) { HomeIcon(R.drawable.ic_info, stringResource(R.string.flow_kept)) }
                IconButton(onClick = { compose = true }, enabled = !busy) { HomeIcon(R.drawable.ic_plus, t(Text.NewStatement)) }
            }
            if (info) Hint(stringResource(R.string.flow_kept))
            if (!loaded && !error) Hint(t(Text.Loading))
            if (loaded && history.isEmpty() && !error) Guide(R.drawable.ic_history, R.string.no_history, R.string.no_reports)
            if (error) {
                Hint(t(Text.Error))
                TextButton(onClick = { refresh++ }) { Text(t(Text.Refresh)) }
            }
            Panel {
                history.forEach { item -> key(item.text("id")) {
                    StatementDetail(vm, item, openRow = {
                        vm.action { detail = vm.walletGet("$statementRoot/${item.text("id")}").jsonObject }
                    }) {}
                } }
            }
            next?.let { page -> Action(Text.More, page != cursor) { cursor = page } }
        }
    }
}

@Composable private fun StatementForm(vm: KeyalaViewModel, walletScope: WalletScope, created: (JsonObject) -> Unit) {
    val busy by vm.busy.collectAsStateWithLifecycle()
    val keys by vm.keys.collectAsStateWithLifecycle()
    val providers by vm.providers.collectAsStateWithLifecycle()
    val grants by vm.grants.collectAsStateWithLifecycle()
    val today = remember { LocalDate.now(ZoneOffset.UTC) }
    val first = today.withDayOfMonth(1)
    var preset by remember { mutableIntStateOf(0) }
    var from by remember { mutableStateOf(first.minusMonths(1).toString()) }
    var through by remember { mutableStateOf(first.minusDays(1).toString()) }
    var scope by remember { mutableStateOf(walletScope) }
    val locale = LocalConfiguration.current.locales[0].language
    var language by remember { mutableStateOf(when (locale) { "zh" -> "zh-Hant"; "ja" -> "ja"; else -> "en" }) }
    var granularity by remember { mutableStateOf("key_app_model") }
    var label by remember { mutableStateOf("") }
    var csv by remember { mutableStateOf(false) }
    var requestOptions by remember { mutableStateOf<Pair<WalletPeriod, WalletScope>?>(null) }
    var options by remember(requestOptions) { mutableStateOf<List<JsonObject>?>(null) }
    var selected by remember(requestOptions) { mutableStateOf<Set<String>>(emptySet()) }
    var failed by remember(requestOptions) { mutableStateOf(false) }
    var retry by remember { mutableIntStateOf(0) }
    var preview by remember { mutableStateOf(false) }
    val period = parseStatementPeriod(from, through)?.takeIf { it.to <= today.plusDays(1) }
    val optionInput = period?.let { it to scope }
    val apps = options.orEmpty()
    val active = requestOptions != null && requestOptions == optionInput
    val appNames = apps.associate { it.appId() to it.appName() }
    var chooseScope by remember { mutableStateOf(false) }
    var historicalApps by remember(period) { mutableStateOf<List<JsonObject>>(emptyList()) }

    LaunchedEffect(chooseScope, period) {
        val window = period?.takeIf { chooseScope } ?: return@LaunchedEffect
        try {
            historicalApps = vm.walletGet(walletPath("$statementRoot/options", "from" to window.from.toString(),
                "to" to window.to.toString(), "scope_type" to "all",
            )).jsonObject["apps"]?.objects().orEmpty()
        } catch (e: CancellationException) { throw e } catch (_: Exception) { historicalApps = emptyList() }
    }

    LaunchedEffect(optionInput) { requestOptions = optionInput }
    LaunchedEffect(requestOptions, retry) {
        val (window, filter) = requestOptions ?: return@LaunchedEffect
        failed = false
        try {
            options = vm.walletGet(walletPath("$statementRoot/options", "from" to window.from.toString(),
                "to" to window.to.toString(), "scope_type" to filter.type, "scope_id" to filter.id
            )).jsonObject["apps"]?.objects().orEmpty().filter { it.appId().isNotBlank() }
            selected = options.orEmpty().map { it.appId() }.toSet()
        } catch (e: CancellationException) { throw e } catch (_: Exception) { failed = true }
    }

    if (preview && period != null && active) {
        ReviewDialog(t(Text.StatementPreview), { preview = false }) {
            Field(Text.StatementFrom, from)
            Field(Text.StatementTo, through)
            Field(Text.StatementScope, scope.id ?: t(Text.StatementAll))
            Field(Text.StatementLanguage, when (language) { "zh-Hant" -> "繁體中文"; "ja" -> "日本語"; else -> "English" })
            Field(Text.StatementGranularity, t(when (granularity) {
                "day" -> Text.StatementByDay
                "request" -> Text.StatementByRequest
                else -> Text.StatementByGroup
            }))
            if (label.isNotBlank()) Field(Text.StatementLabel, label)
            val chosen = apps.filter { it.appId() in selected }
            chosen.forEach { item -> Text(item.appName()) }
            listOf("requests" to Text.Requests, "metered" to Text.Metered, "unmetered" to Text.Unmetered,
                "uncertain" to Text.Uncertain).forEach { (field, name) ->
                Field(name, chosen.sumOf { it.text(field).toLongOrNull() ?: 0L }.toString())
            }
            val known = chosen.mapNotNull { it.cost() }.reduceOrNull(java.math.BigDecimal::add)
            Field(Text.KnownCost, known?.let { money(JsonPrimitive(it)) } ?: t(Text.UnknownCost))
            Field(Text.StatementFee, "$0")
            Hint(if (csv) "PDF + CSV" else "PDF")
            Hint(t(Text.StatementRetention))
            Action(Text.CreateStatement, !busy) {
                vm.mutate("POST", statementRoot, statementBody(period, scope, selected, csv, language, granularity, label)) {
                    created(it.jsonObject)
                }
            }
        }
    }
    Text(stringResource(R.string.flow_period))
    ShellSegments(listOf(stringResource(R.string.flow_last), stringResource(R.string.flow_this), stringResource(R.string.flow_custom)), preset) {
        preset = it
        if (it != 2) {
            from = (if (it == 0) first.minusMonths(1) else first).toString()
            through = (if (it == 0) first.minusDays(1) else today).toString()
        }
    }
    if (preset == 2) {
        WalletInput(from, { from = it }, Text.StatementFrom)
        WalletInput(through, { through = it }, Text.StatementTo)
    } else Hint("$from – $through UTC")
    val proxyProviders = providers.filter { it.hasCapability("proxy") }
    val usageOnlyProviders = providers.filter { it.hasCapability("usage_connection") && !it.hasCapability("proxy") }
        .map { it.text("id") }.toSet()
    val eligibleKeys = keys.filter { it.text("vendor") !in usageOnlyProviders }
    val scopeChoices = buildList {
        add(WalletScope("all") to t(Text.StatementAll))
        proxyProviders.forEach { add(WalletScope("vendor", it.text("id"), it.text("id")) to it.text("name").ifBlank { it.text("id") }) }
        eligibleKeys.map { it.text("project") }.filter(String::isNotBlank).distinct().sorted().forEach {
            add(WalletScope("project", it) to "${t(Text.Project)} • $it")
        }
        eligibleKeys.forEach { add(WalletScope("key", it.text("id"), it.text("vendor")) to keyLabel(it)) }
        (historicalApps + grants.map { it.obj("app") }).filter { it.appId().isNotBlank() }.distinctBy { it.appId() }.forEach {
            add(WalletScope("app", it.appId()) to it.appName())
        }
    }
    fun scopeName() = scopeChoices.find { (candidate, _) -> candidate.type == scope.type && candidate.id == scope.id }?.second ?: scope.id.orEmpty()
    var picker by remember { mutableStateOf("") }
    Panel {
        PanelRow(t(Text.Keys), scopeName()) { chooseScope = true }
        PanelRow(t(Text.Apps), if (active && options != null) "${selected.size} / ${apps.size}" else "—") { picker = "apps" }
        PanelRow(t(Text.StatementLanguage), when (language) { "zh-Hant" -> "繁體中文"; "ja" -> "日本語"; else -> "English" }) { picker = "language" }
        PanelRow(t(Text.StatementGranularity), t(when (granularity) {
            "day" -> Text.StatementByDay
            "request" -> Text.StatementByRequest
            else -> Text.StatementByGroup
        })) { picker = "detail" }
    }
    if (chooseScope) ReviewDialog(t(Text.StatementScope), { chooseScope = false }) {
        scopeChoices.forEach { (choice, name) ->
            Choice(name, choice.type == scope.type && choice.id == scope.id) {
                scope = choice
                chooseScope = false
            }
        }
    }
    if (period == null) Hint(t(Text.InvalidPeriod))
    if (failed) Action(Text.FindApps) { retry++ }
    if (active && !failed && options == null) LinearProgressIndicator(Modifier.fillMaxWidth())
    if (active && options != null && apps.isEmpty()) Hint(t(Text.Empty))
    if (selected.size > 100) Hint(t(Text.StatementAppLimit))
    if (picker == "apps") ReviewDialog(t(Text.StatementApps), { picker = "" }) {
        TextButton(onClick = { selected = appNames.keys }) { Text(t(Text.AllApps)) }
        TextButton(onClick = { selected = emptySet() }) { Text(t(Text.NoApps)) }
        apps.forEach { item ->
            val id = item.appId()
            val checked = id in selected
            CheckChoice(item.appName(), checked) { selected = if (checked) selected - id else selected + id }
        }
        Action(Text.Okay) { picker = "" }
    }
    if (picker == "language") ReviewDialog(t(Text.StatementLanguage), { picker = "" }) {
        listOf("en" to "English", "zh-Hant" to "繁體中文", "ja" to "日本語").forEach { (id, name) ->
            Choice(name, language == id) { language = id; picker = "" }
        }
    }
    if (picker == "detail") ReviewDialog(t(Text.StatementGranularity), { picker = "" }) {
        listOf("key_app_model" to Text.StatementByGroup, "day" to Text.StatementByDay, "request" to Text.StatementByRequest).forEach { (id, name) ->
            Choice(t(name), granularity == id) { granularity = id }
        }
        WalletInput(label, { label = it }, Text.StatementLabel)
        Action(Text.Okay) { picker = "" }
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Checkbox(true, null, enabled = false)
        Text("PDF", Modifier.weight(1f))
        Box(Modifier.weight(1f)) { CheckChoice("CSV", csv) { csv = !csv } }
    }
    Action(Text.StatementPreview, active && !failed && selected.size in 1..100 && selected.all { it in appNames } && !busy && label.trim().length <= 80) { preview = true }
}

@Composable private fun CheckChoice(label: String, checked: Boolean, toggle: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(checked, role = Role.Checkbox, onValueChange = { toggle() }),
        verticalAlignment = androidx.compose.ui.Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Checkbox(checked, onCheckedChange = null)
        Text(label, Modifier.weight(1f))
    }
}

private fun JsonObject.appId() = text("app_id").ifBlank { text("id") }
private fun JsonObject.appName() = text("app_name").ifBlank { text("name") }.ifBlank { appId() }
private fun statementName(value: JsonObject) =
    value.text("number").ifBlank { value.text("id") }
private fun inclusiveEnd(period: JsonObject) =
    runCatching { LocalDate.parse(period.text("to")).minusDays(1).toString() }.getOrDefault(period.text("to"))

@Composable private fun StatementDetail(vm: KeyalaViewModel, item: JsonObject, openRow: (() -> Unit)? = null, deleted: () -> Unit) {
    val busy by vm.busy.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val id = item.text("id")
    val name = statementName(item)
    val sessionRevision = vm.sessionRevision
    var error by remember(id) { mutableStateOf(false) }
    var loading by remember(id) { mutableStateOf(false) }
    var remove by remember(id) { mutableStateOf(false) }
    var saveBytes by remember(id) { mutableStateOf<ByteArray?>(null) }
    fun save(uri: Uri?) {
        val bytes = saveBytes
        saveBytes = null
        if (uri != null && bytes != null && vm.sessionRevision == sessionRevision) scope.launch {
            try {
                if (vm.sessionRevision != sessionRevision) return@launch
                withContext(Dispatchers.IO) {
                    ensureActive()
                    (context.contentResolver.openOutputStream(uri) ?: throw IOException("Unavailable output")).use { it.write(bytes) }
                }
            } catch (e: CancellationException) { throw e } catch (_: Exception) { error = true }
        }
    }
    val pdfSave = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf"), ::save)
    val csvSave = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv"), ::save)
    fun file(format: String, operation: String) {
        loading = true
        error = false
        scope.launch {
            try {
                if (vm.sessionRevision != sessionRevision) return@launch
                val mime = if (format == "pdf") "application/pdf" else "text/csv"
                val bytes = vm.statementFile("$statementRoot/$id/files/$format", mime)
                val metadata = item["files"]?.objects()?.find { it.text("format") == format }
                val filename = metadata?.text("filename")?.removeSuffix(".$format")
                    ?.takeIf { it.matches(Regex("[A-Za-z0-9_-]+")) } ?: id
                val valid = withContext(Dispatchers.Default) { matchesStatementFile(bytes, metadata) }
                if (!valid) throw IOException("Statement file integrity check failed")
                ensureActive()
                if (vm.sessionRevision != sessionRevision) return@launch
                if (operation == "save") {
                    saveBytes = bytes
                    if (format == "pdf") pdfSave.launch("$filename.pdf") else csvSave.launch("$filename.csv")
                } else {
                    // Stage outside FileProvider; reset cannot race with the main-thread publication.
                    val pending = File.createTempFile("keyala-statement-", ".tmp", context.cacheDir)
                    try {
                        withContext(Dispatchers.IO) { pending.writeBytes(bytes) }
                        ensureActive()
                        if (vm.sessionRevision != sessionRevision) return@launch
                        val folder = File(context.cacheDir, "statements/$id").apply { mkdirs() }
                        val file = File(folder, "$filename.$format")
                        if (!pending.renameTo(file)) throw IOException("Could not publish statement")
                        val uri = statementUri(context, file)
                        val intent = if (operation == "view") Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime)
                                     else Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, uri)
                        intent.clipData = ClipData.newRawUri(filename, uri)
                        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        context.startActivity(Intent.createChooser(intent, null))
                    } finally {
                        pending.delete()
                    }
                }
            } catch (e: CancellationException) { throw e } catch (_: Exception) { error = true } finally { loading = false }
        }
    }
    if (openRow != null) {
        val period = item.obj("period")
        var operation by remember { mutableStateOf("") }
        val both = (item["formats"] as? JsonArray)?.contains(JsonPrimitive("csv")) == true
        fun choose(op: String) { if (both) operation = op else file("pdf", op) }
        Row(Modifier.fillMaxWidth().padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).clickable(onClick = openRow).padding(8.dp)) {
                Text("${period.text("from")} – ${inclusiveEnd(period)}", style = MaterialTheme.typography.titleSmall)
                Hint(name + if (both) "  PDF / CSV" else "  PDF")
            }
            IconButton(onClick = { choose("save") }, enabled = !loading && saveBytes == null) { HomeIcon(R.drawable.ic_download, stringResource(R.string.flow_download)) }
            IconButton(onClick = { choose("share") }, enabled = !loading) { HomeIcon(R.drawable.ic_share, stringResource(R.string.flow_share)) }
        }
        if (operation.isNotBlank()) ReviewDialog(name, { operation = "" }) {
            listOf("pdf", "csv").forEach { format ->
                TextButton(onClick = { file(format, operation); operation = "" }) { Text(format.uppercase()) }
            }
        }
        if (loading) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (error) Hint(t(Text.Error))
        return
    }
    Headline(name)
    item.text("user_label").takeIf(String::isNotBlank)?.let { Text(it) }
    item.text("issued_at").takeIf(String::isNotBlank)?.let { Hint(it) }
    item.text("expires_at").takeIf(String::isNotBlank)?.let { Field(Text.Expires, it) }
    val totals = item.obj("totals")
    val known = totals.cost("known_cost_micro").takeIf { (totals.text("metered").toLongOrNull() ?: 0L) > 0 }
    Field(Text.KnownCost, known?.let { money(JsonPrimitive(it)) } ?: t(Text.UnknownCost))
    Field(Text.StatementFee, totals.cost("fee_micro")?.let { money(JsonPrimitive(it)) } ?: "$0")
    val window = item.obj("period")
    Field(Text.StatementFrom, window.text("from"))
    Field(Text.StatementTo, inclusiveEnd(window))
    if (item.flag("provisional")) Hint(t(Text.Provisional))
    Hint(t(Text.StatementRetention))
    val ready = !busy && !loading && saveBytes == null
    if (loading) Hint(t(Text.Loading))
    if (error) Hint(t(Text.Error))
    Action(Text.ViewPdf, ready) { file("pdf", "view") }
    Action(Text.SharePdf, ready) { file("pdf", "share") }
    Action(Text.SavePdf, ready) { file("pdf", "save") }
    if ((item["formats"] as? JsonArray)?.contains(JsonPrimitive("csv")) == true) {
        Action(Text.ShareCsv, ready) { file("csv", "share") }
        Action(Text.SaveCsv, ready) { file("csv", "save") }
    }
    Action(Text.Delete, ready) { remove = true }
    if (remove) ConfirmDialog(Text.Delete, Text.StatementDelete, { remove = false }) {
        vm.mutate("DELETE", "$statementRoot/$id") {
            clearStatementCache(context, id)
            remove = false
            deleted()
        }
    }
}

internal fun matchesStatementFile(bytes: ByteArray, metadata: JsonObject?): Boolean {
    if (metadata == null || metadata.text("bytes").toLongOrNull() != bytes.size.toLong()) return false
    val hash = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
    return metadata.text("sha256").equals(hash, ignoreCase = true)
}

private fun statementUri(context: Context, file: File): Uri =
    FileProvider.getUriForFile(context, "${context.packageName}.statements", file)

internal fun clearStatementCache(context: Context, statementId: String? = null) {
    val root = File(context.cacheDir, "statements")
    val target = if (statementId == null) root else {
        if (!statementId.matches(Regex("[A-Za-z0-9_-]+"))) return
        File(root, statementId)
    }
    target.walkBottomUp().forEach { file ->
        if (file.isFile) {
            runCatching { context.revokeUriPermission(statementUri(context, file), Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        }
        file.delete()
    }
}

internal fun clearOrphanedStatementDownloads(context: Context) {
    clearStatementCache(context)
    context.cacheDir.listFiles()?.filter { it.name.startsWith("keyala-statement-") && it.name.endsWith(".tmp") }
        ?.forEach { it.delete() }
}
