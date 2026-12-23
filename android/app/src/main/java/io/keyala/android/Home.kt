package io.keyala.android

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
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
    Row(Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top)).padding(start = 20.dp, end = 12.dp, top = 10.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), fontFamily = FontFamily.SansSerif, fontSize = 31.sp,
            lineHeight = 39.sp, fontWeight = FontWeight.SemiBold)
        actions()
    }
}

@Composable
internal fun Segments(first: String, second: String, selectedSecond: Boolean, change: (Boolean) -> Unit) {
    ShellSegments(listOf(first, second), if (selectedSecond) 1 else 0) { change(it == 1) }
}

@Composable
internal fun EmptyHome(title: Int, icon: Int, add: (() -> Unit)? = null) {
    val height = with(androidx.compose.ui.platform.LocalDensity.current) {
        androidx.compose.ui.platform.LocalWindowInfo.current.containerSize.height.toDp()
    }
    Column(Modifier.fillMaxWidth().heightIn(min = (height - 378.dp).coerceAtLeast(226.dp)),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically)) {
        Box(Modifier.size(128.dp)) {
            Image(painterResource(R.drawable.spot_koala), null, Modifier.fillMaxSize())
            Image(painterResource(icon), null, Modifier.fillMaxSize())
        }
        Text(stringResource(title), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
        if (add != null) Button(onClick = add, modifier = Modifier.heightIn(min = 48.dp).widthIn(min = 200.dp),
            shape = RoundedCornerShape(14.dp)) {
            HomeIcon(R.drawable.ic_plus)
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.shell_add))
        }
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
