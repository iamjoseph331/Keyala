package io.keyala.android

import androidx.compose.foundation.*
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun HomeIcon(id: Int, label: String? = null) {
    Icon(painterResource(id), label, Modifier.size(24.dp))
}

@Composable
internal fun PageTitle(title: String, actions: @Composable RowScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().statusBarsPadding().padding(start = 20.dp, end = 12.dp, top = 10.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), fontFamily = FontFamily.Serif, fontSize = 31.sp,
            lineHeight = 39.sp, fontWeight = FontWeight.SemiBold)
        actions()
    }
}

@Composable
internal fun WelcomeHero(options: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text("Keyala", Modifier.weight(1f), fontFamily = FontFamily.Serif, fontSize = 27.sp, fontWeight = FontWeight.Bold)
        AppearanceRow(compact = true)
        IconButton(onClick = options) { HomeIcon(R.drawable.ic_settings, stringResource(R.string.more_options)) }
    }
    val sky = if (isSystemInDarkTheme()) LocalAccent.current.deep else colors.secondaryContainer
    Image(painterResource(R.drawable.welcome_scene), null,
        Modifier.fillMaxWidth().aspectRatio(360f / 206f).clip(RoundedCornerShape(32.dp))
            .background(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(sky, colors.primary.copy(alpha = 0.42f)))),
        contentScale = androidx.compose.ui.layout.ContentScale.FillWidth)
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(stringResource(R.string.hero_title), fontFamily = FontFamily.Serif, fontSize = 29.sp,
            lineHeight = 36.sp, fontWeight = FontWeight.Bold, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        Text(stringResource(R.string.hero_body), color = colors.onSurfaceVariant,
            textAlign = androidx.compose.ui.text.style.TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
internal fun SignInAction(label: Text, icon: Int, enabled: Boolean, click: () -> Unit) {
    Button(onClick = click, enabled = enabled, shape = RoundedCornerShape(18.dp),
        modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
        HomeIcon(icon)
        Spacer(Modifier.width(12.dp))
        Text(t(label), style = MaterialTheme.typography.titleMedium)
    }
}

@Composable
internal fun Segments(first: String, second: String, selectedSecond: Boolean, change: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().selectableGroup().background(MaterialTheme.colorScheme.surfaceVariant,
        RoundedCornerShape(15.dp)).padding(4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        listOf(first, second).forEachIndexed { i, label ->
            val active = selectedSecond == (i == 1)
            Box(Modifier.weight(1f).clip(RoundedCornerShape(11.dp))
                .background(if (active) MaterialTheme.colorScheme.surface else Color.Transparent)
                .selectable(active, role = Role.Tab) { change(i == 1) }
                .heightIn(min = 44.dp).padding(6.dp), contentAlignment = Alignment.Center) {
                Text(label, color = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    fontWeight = if (active) FontWeight.Bold else FontWeight.Normal)
            }
        }
    }
}

@Composable
internal fun ScanAction(scan: () -> Unit) {
    Button(onClick = scan, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp), shape = RoundedCornerShape(15.dp)) {
        HomeIcon(R.drawable.ic_scan)
        Spacer(Modifier.width(10.dp))
        Text(t(Text.Scan), style = MaterialTheme.typography.titleMedium)
    }
}

@Composable
internal fun Guide(icon: Int, title: Int, hint: Int, action: (@Composable () -> Unit)? = null) {
    Receipt {
        Surface(shape = RoundedCornerShape(14.dp), color = MaterialTheme.colorScheme.secondaryContainer,
            contentColor = MaterialTheme.colorScheme.primary) {
            Box(Modifier.padding(12.dp)) { HomeIcon(icon) }
        }
        Text(stringResource(title), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Medium)
        Hint(stringResource(hint))
        action?.invoke()
    }
}

@Composable
internal fun Destination(label: String, icon: Int, click: () -> Unit) {
    Surface(onClick = click, shape = RoundedCornerShape(16.dp), border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)) {
        Row(Modifier.fillMaxWidth().padding(16.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            HomeIcon(icon)
            Text(label, Modifier.weight(1f), fontWeight = FontWeight.Medium)
            HomeIcon(R.drawable.ic_next)
        }
    }
}
