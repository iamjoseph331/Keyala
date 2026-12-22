package io.keyala.android

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

internal enum class WalletAction { Add, Statements, Manage }

@Composable
internal fun ShellSegments(labels: List<String>, selected: Int, select: (Int) -> Unit) {
    val palette = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(24.dp)
    val large = LocalDensity.current.fontScale >= 1.5f
    Row(Modifier.fillMaxWidth().selectableGroup().clip(shape).border(1.dp, palette.outline, shape)
        .height(IntrinsicSize.Max)) {
        labels.forEachIndexed { i, label ->
            val active = i == selected
            val fill by androidx.compose.animation.animateColorAsState(
                if (active) palette.secondaryContainer else Color.Transparent, label = "choice")
            if (i > 0) VerticalDivider(color = palette.outline)
            Row(Modifier.weight(1f).fillMaxHeight().heightIn(min = 48.dp)
                .background(fill)
                .selectable(active, role = Role.Tab) { select(i) }.padding(horizontal = 6.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
                if (active && !large) {
                    Icon(androidx.compose.ui.res.painterResource(R.drawable.ic_check), null, Modifier.size(17.dp))
                    Spacer(Modifier.width(6.dp))
                }
                Text(label, style = MaterialTheme.typography.labelLarge,
                    fontWeight = if (active) FontWeight.Bold else FontWeight.Medium)
            }
        }
    }
}

@Composable
internal fun ShellFab(scan: Boolean, close: Boolean = false, action: () -> Unit) {
    val label = if (close) t(Text.Close) else if (scan) t(Text.Scan) else stringResource(R.string.shell_menu)
    val rotation by androidx.compose.animation.core.animateFloatAsState(if (close) 45f else 0f, spring(), label = "open menu")
    FloatingActionButton(onClick = action, modifier = Modifier.size(56.dp), shape = RoundedCornerShape(16.dp),
        containerColor = MaterialTheme.colorScheme.primary, contentColor = MaterialTheme.colorScheme.onPrimary) {
        Box(Modifier.graphicsLayer { rotationZ = rotation }) {
            HomeIcon(if (scan) R.drawable.ic_scan else R.drawable.ic_plus, label)
        }
    }
}

@Composable
internal fun ShellActions(
    tab: Int, bottomPx: Int, scan: () -> Unit,
    manual: () -> Unit, coupons: () -> Unit, wallet: (WalletAction) -> Unit,
) {
    var expanded by remember(tab) { mutableStateOf(false) }
    val dismiss: () -> Unit = { expanded = false }
    val apps = tab == 1
    ShellFab(tab == 0) { if (tab == 0) scan() else expanded = true }
    if (!expanded) return
    val bottom = with(LocalDensity.current) { bottomPx.toDp() }
    Dialog(onDismissRequest = dismiss, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val progress = remember { Animatable(0f) }
        LaunchedEffect(Unit) { progress.animateTo(1f, spring(dampingRatio = 0.78f, stiffness = 450f)) }
        Box(Modifier.fillMaxSize().clickable(remember { MutableInteractionSource() }, null, onClickLabel = t(Text.Close), onClick = dismiss),
            contentAlignment = Alignment.BottomEnd) {
            Column(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(
                WindowInsetsSides.Horizontal + WindowInsetsSides.Top
            )).padding(bottom = bottom + 16.dp, end = 16.dp, start = 16.dp)
                .verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.End,
                verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Column(Modifier.graphicsLayer {
                    alpha = progress.value.coerceIn(0f, 1f)
                    translationY = (1 - progress.value) * 32.dp.toPx()
                }, horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (apps) {
                        MenuAction(R.string.shell_scan_qr, R.drawable.ic_scan) { dismiss(); scan() }
                        MenuAction(R.string.shell_enter, R.drawable.ic_keyboard) { dismiss(); manual() }
                        MenuAction(R.string.shell_coupons, R.drawable.ic_ticket) { dismiss(); coupons() }
                    } else {
                        MenuAction(R.string.shell_add, R.drawable.ic_plus) { dismiss(); wallet(WalletAction.Add) }
                        MenuAction(R.string.shell_statements, R.drawable.ic_receipt) { dismiss(); wallet(WalletAction.Statements) }
                    }
                }
                ShellFab(false, true, dismiss)
            }
        }
    }
}

@Composable private fun MenuAction(label: Int, icon: Int, action: () -> Unit) {
    Surface(onClick = action, modifier = Modifier.semantics { role = Role.Button }, shape = RoundedCornerShape(20.dp), shadowElevation = 2.dp) {
        Row(Modifier.heightIn(min = 52.dp).padding(horizontal = 18.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(label), Modifier.weight(1f, fill = false), fontWeight = FontWeight.SemiBold)
            HomeIcon(icon)
        }
    }
}

@Composable
internal fun FlowTitle(label: String, back: () -> Unit, actions: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = back) { HomeIcon(R.drawable.ic_back, stringResource(R.string.flow_back)) }
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
        actions()
    }
}

@Composable
internal fun Panel(content: @Composable ColumnScope.() -> Unit) {
    Surface(Modifier.fillMaxWidth(), shape = RoundedCornerShape(20.dp)) { Column(content = content) }
}

@Composable
internal fun AmountText(value: String, style: androidx.compose.ui.text.TextStyle = LocalTextStyle.current) {
    Text(value, Modifier.horizontalScroll(rememberScrollState()), style = style, softWrap = false,
        maxLines = 1, fontWeight = FontWeight.Bold)
}

@Composable
internal fun PanelRow(name: String, sub: String = "", amount: String = "", vendor: String = "",
                      warning: Boolean = false, icon: Int? = null, click: (() -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().then(if (click == null) Modifier else Modifier.clickable(onClick = click))
        .heightIn(min = 62.dp).padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        val stacked = amount.isNotEmpty() && LocalDensity.current.fontScale >= 1.3f
        if (icon != null) HomeIcon(icon) else if (vendor.isNotEmpty()) ProviderLogo(vendor)
        Column(Modifier.weight(1f)) {
            Text(name, style = MaterialTheme.typography.titleMedium)
            if (sub.isNotBlank()) Text(sub, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            if (stacked) AmountText(amount, MaterialTheme.typography.titleMedium)
        }
        if (warning) Icon(androidx.compose.ui.res.painterResource(R.drawable.ic_info), t(Text.Attention), Modifier.size(18.dp), tint = Color(0xFFC17714))
        if (amount.isNotEmpty()) {
            if (!stacked) Box(Modifier.widthIn(max = 136.dp)) { AmountText(amount, MaterialTheme.typography.titleMedium) }
        }
        else if (click != null) HomeIcon(R.drawable.ic_next)
    }
}

@Composable
internal fun ProviderLogo(vendor: String, size: androidx.compose.ui.unit.Dp = 30.dp) {
    val dark = MaterialTheme.colorScheme.surface.red < 0.5f
    val logo = when (vendor.lowercase()) {
        "openai" -> if (dark) R.drawable.vendor_openai_dark else R.drawable.vendor_openai
        "openrouter" -> if (dark) R.drawable.vendor_openrouter_dark else R.drawable.vendor_openrouter
        "anthropic" -> R.drawable.vendor_anthropic
        "elevenlabs" -> R.drawable.vendor_elevenlabs
        "gemini" -> R.drawable.vendor_gemini
        else -> return AgentProviderMark(vendor, size)
    }
    Image(androidx.compose.ui.res.painterResource(logo), null, Modifier.size(size).clip(RoundedCornerShape(6.dp))
        .background(if (dark && vendor in listOf("anthropic","elevenlabs")) Color.White else Color.Transparent))
}

@Composable
internal fun StopAccessButton(enabled: Boolean, stop: () -> Unit) {
    var confirming by remember { mutableStateOf(false) }
    IconButton(onClick = { confirming = true }, enabled = enabled) {
        CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.error) {
            HomeIcon(R.drawable.ic_stop, t(Text.StopAll))
        }
    }
    if (confirming) {
        val close = { confirming = false }
        AlertDialog(
            onDismissRequest = close,
            title = { Text(t(Text.StopAll)) },
            text = { Text(t(Text.StopAllHint)) },
            dismissButton = { OutlinedButton(onClick = close, modifier = Modifier.heightIn(min = 48.dp)) { Text(t(Text.Cancel)) } },
            confirmButton = {
                Button(onClick = { close(); stop() }, enabled = enabled,
                    colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.error),
                    modifier = Modifier.heightIn(min = 48.dp)) { Text(t(Text.Confirm)) }
            }
        )
    }
}

internal val LocalDepth = compositionLocalOf<Animatable<Float, androidx.compose.animation.core.AnimationVector1D>?> { null }

@Composable
internal fun DepthMotion(route: Any, back: () -> Unit) {
    val shift = LocalDepth.current
    val reduce = !android.animation.ValueAnimator.areAnimatorsEnabled()
    LaunchedEffect(route) {
        if (shift != null && !reduce) {
            shift.snapTo(.12f)
            shift.animateTo(0f, androidx.compose.animation.core.tween(300))
        }
    }
    if (android.os.Build.VERSION.SDK_INT >= 34 && !reduce && shift != null) {
        androidx.activity.compose.PredictiveBackHandler { progress ->
            try {
                progress.collect { shift.snapTo(it.progress * .9f) }
                shift.snapTo(0f)
                back()
            } catch (cancel: kotlinx.coroutines.CancellationException) {
                shift.snapTo(0f)
                throw cancel
            }
        }
    } else androidx.activity.compose.BackHandler(onBack = back)
}
