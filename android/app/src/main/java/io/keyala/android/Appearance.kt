package io.keyala.android

import android.content.Context
import androidx.appcompat.app.AppCompatDelegate
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.os.LocaleListCompat
import androidx.core.content.edit

private fun Context.displayPrefs() = getSharedPreferences("display", Context.MODE_PRIVATE)
private val modes = listOf(AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM,
    AppCompatDelegate.MODE_NIGHT_NO, AppCompatDelegate.MODE_NIGHT_YES)

internal fun restoreAppearance(context: Context) {
    AppCompatDelegate.setDefaultNightMode(context.displayPrefs().getInt("mode", modes.first()))
}

internal enum class Accent(val title: Int, val ink: Color, val bright: Color, val deep: Color) {
    Leaf(R.string.leaf_color, Color(0xFF24654B), Color(0xFFA1DEB7), Color(0xFF174935)),
    Ocean(R.string.ocean_color, Color(0xFF235E8A), Color(0xFFA5D4FF), Color(0xFF173E66)),
    Plum(R.string.plum_color, Color(0xFF854567), Color(0xFFF8B7D6), Color(0xFF592D48))
}

internal val LocalAccent = compositionLocalOf { Accent.Leaf }
private val LocalPickAccent = compositionLocalOf<(Accent) -> Unit> { {} }

@Composable
internal fun DisplayPreferences(content: @Composable () -> Unit) {
    val prefs = LocalContext.current.displayPrefs()
    var accent by remember { mutableStateOf(Accent.entries.firstOrNull { it.name == prefs.getString("accent", null) } ?: Accent.Leaf) }
    CompositionLocalProvider(LocalAccent provides accent, LocalPickAccent provides {
        accent = it
        prefs.edit { putString("accent", accent.name) }
    }, content = content)
}

@Composable
internal fun AppearanceRow(compact: Boolean = false) {
    var open by rememberSaveable { mutableStateOf(false) }
    val prefs = LocalContext.current.displayPrefs()
    val language = AppCompatDelegate.getApplicationLocales().toLanguageTags().substringBefore(',')
    val languages = listOf("" to stringResource(R.string.follow_device), "en" to "English",
        "zh-TW" to "繁體中文", "ja" to "日本語")
    val mode = prefs.getInt("mode", modes.first())
    val labels = listOf(R.string.follow_device, R.string.mode_light, R.string.mode_dark)
    val accent = LocalAccent.current
    val choose = LocalPickAccent.current
    val colors = MaterialTheme.colorScheme
    val title = stringResource(R.string.display_options)
    if (compact) IconButton(onClick = { open = true }) { HomeIcon(R.drawable.ic_palette, title) }
    else Surface(onClick = { open = true }, shape = RoundedCornerShape(22.dp), color = colors.secondaryContainer) {
        Row(Modifier.fillMaxWidth().padding(17.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Surface(shape = CircleShape, color = colors.primary) {
                Box(Modifier.padding(11.dp)) { HomeIcon(R.drawable.ic_palette) }
            }
            Column(Modifier.weight(1f)) {
                Text(title, fontWeight = FontWeight.SemiBold)
                Text(listOf(languages.firstOrNull { it.first == language }?.second ?: languages.first().second,
                    stringResource(labels[modes.indexOf(mode).coerceAtLeast(0)]), stringResource(accent.title))
                    .joinToString(" / "), style = MaterialTheme.typography.bodySmall)
            }
            HomeIcon(R.drawable.ic_next)
        }
    }
    if (open) AlertDialog(onDismissRequest = { open = false }, title = { Text(title) },
        containerColor = colors.surface,
        confirmButton = { TextButton(onClick = { open = false }) { Text(t(Text.Close)) } },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(stringResource(R.string.app_language), style = MaterialTheme.typography.titleMedium)
                Column(Modifier.selectableGroup()) {
                    languages.forEach { (tag, name) ->
                        Row(Modifier.fillMaxWidth().selectable(language == tag, role = Role.RadioButton) {
                            AppCompatDelegate.setApplicationLocales(LocaleListCompat.forLanguageTags(tag))
                        }.heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(name, Modifier.weight(1f))
                            RadioButton(language == tag, onClick = null)
                        }
                    }
                }
                HorizontalDivider()
                Text(stringResource(R.string.app_theme), style = MaterialTheme.typography.titleMedium)
                Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    modes.forEachIndexed { i, value ->
                        val selected = value == mode
                        Column(Modifier.weight(1f).clip(RoundedCornerShape(14.dp))
                            .background(if (selected) colors.secondaryContainer else colors.surfaceVariant)
                            .selectable(selected, role = Role.RadioButton) {
                                prefs.edit { putInt("mode", value) }
                                AppCompatDelegate.setDefaultNightMode(value)
                            }.padding(vertical = 10.dp), horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Row(Modifier.size(42.dp, 32.dp).clip(RoundedCornerShape(7.dp))) {
                                repeat(2) { half ->
                                    val dark = i == 2 || (i == 0 && half == 1)
                                    Box(Modifier.weight(1f).fillMaxHeight().background(if (dark) Color(0xFF242424) else Color.White))
                                }
                            }
                            Text(stringResource(labels[i]), style = MaterialTheme.typography.labelMedium,
                                color = if (selected) colors.primary else colors.onSurface)
                        }
                    }
                }
                Text(stringResource(R.string.app_accent), style = MaterialTheme.typography.titleMedium)
                FlowRow(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.SpaceEvenly,
                    verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Accent.entries.forEach { item ->
                        Column(Modifier.widthIn(min = 76.dp).selectable(item == accent, role = Role.RadioButton) { choose(item) }
                            .padding(vertical = 6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                            Box(Modifier.size(42.dp).background(item.ink, CircleShape), contentAlignment = Alignment.Center) {
                                if (item == accent) Icon(androidx.compose.ui.res.painterResource(R.drawable.ic_check), null, tint = Color.White)
                            }
                            Spacer(Modifier.height(5.dp))
                            Text(stringResource(item.title), style = MaterialTheme.typography.labelSmall)
                        }
                    }
                }
            }
        })
}

@Composable
internal fun AppearanceModes() {
    val prefs = LocalContext.current.displayPrefs()
    var mode by remember { mutableIntStateOf(prefs.getInt("mode", modes.first())) }
    val labels = listOf(R.string.shell_auto, R.string.mode_light, R.string.mode_dark)
    Text(stringResource(R.string.shell_appearance), style = MaterialTheme.typography.labelLarge)
    ShellSegments(labels.map { stringResource(it) }, modes.indexOf(mode)) { index ->
        mode = modes[index]
        prefs.edit { putInt("mode", modes[index]) }
        AppCompatDelegate.setDefaultNightMode(modes[index])
    }
}

@Composable internal fun LanguagePage() {
    val tag = AppCompatDelegate.getApplicationLocales().toLanguageTags().substringBefore(',')
    Panel {
        Column(Modifier.padding(horizontal = 16.dp).selectableGroup()) {
            listOf("" to stringResource(R.string.follow_device), "en" to "English", "zh-TW" to "繁體中文", "ja" to "日本語").forEach { (id, label) ->
                Choice(label, tag == id) { AppCompatDelegate.setApplicationLocales(LocaleListCompat.forLanguageTags(id)) }
            }
        }
    }
}

@Composable internal fun ThemePage() {
    AppearanceModes()
    val choose = LocalPickAccent.current
    val current = LocalAccent.current
    Text(stringResource(R.string.app_accent), style = MaterialTheme.typography.labelLarge)
    FlowRow(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.SpaceEvenly,
        verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Accent.entries.forEach { item ->
            val active = current == item
            Column(Modifier.widthIn(min = 76.dp).selectable(active, role = Role.RadioButton) { choose(item) }.padding(6.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.size(58.dp).background(item.ink, RoundedCornerShape(18.dp)), contentAlignment = Alignment.Center) {
                    if (active) CompositionLocalProvider(LocalContentColor provides Color.White) { HomeIcon(R.drawable.ic_check) }
                }
                Text(stringResource(item.title), style = MaterialTheme.typography.labelMedium)
            }
        }
    }
    Panel {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Surface(color = current.deep, contentColor = Color.White, shape = RoundedCornerShape(16.dp)) {
                Text("$5.33", Modifier.fillMaxWidth().padding(18.dp), style = MaterialTheme.typography.headlineLarge)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                listOf(Text.Deny, Text.Allow).forEach { label ->
                    Surface(Modifier.weight(1f), shape = RoundedCornerShape(12.dp),
                        color = if (label == Text.Allow) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant) {
                        Text(t(label), Modifier.padding(12.dp), textAlign = androidx.compose.ui.text.style.TextAlign.Center)
                    }
                }
            }
        }
    }
}

internal fun maskedEmail(email: String): String {
    val name = email.substringBefore('@')
    val domain = email.substringAfter('@', "")
    if (name.isBlank() || domain.isBlank()) return "—"
    val suffix = domain.substringAfterLast('.', "")
    return name.take(1) + "•••@" + domain.take(1) + "•••" + if (suffix.isEmpty()) "" else ".$suffix"
}

@Composable
internal fun ToggleRow(label: String, enabled: Boolean, change: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).toggleable(enabled, role = Role.Switch, onValueChange = change)
        .padding(horizontal = 16.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        Switch(enabled, onCheckedChange = null)
    }
}
