@file:OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
package io.keyala.android

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.keyala.android.platform.Identity
import kotlinx.coroutines.launch
import kotlinx.serialization.json.jsonObject

@Composable
internal fun Welcome(
    vm: KeyalaViewModel, identity: Identity, pending: Boolean, snackbar: SnackbarHostState,
    scan: () -> Unit, code: () -> Unit, serverPicker: () -> Unit, operator: () -> Unit,
) {
    val methods by vm.methods.collectAsStateWithLifecycle()
    val server by vm.server.collectAsStateWithLifecycle()
    val busy by vm.busy.collectAsStateWithLifecycle()
    val google = methods.flag("google") && BuildConfig.GOOGLE_WEB_CLIENT_ID.isNotBlank()
    val passkey = supportedPasskeys(server, methods)
    val showOperator = supportsPasswordSignIn(server, methods)
    var settings by rememberSaveable { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val info = stringResource(R.string.google_independent)
    val wideType = LocalDensity.current.fontScale > 1.25f
    BoxWithConstraints(Modifier.fillMaxSize().background(Color(0xFFDDEBD9))) {
        val viewport = maxWidth
        val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
        val minPanel = 302.dp + bottom + (if (pending) 82.dp else 0.dp)
        val sceneHeight = (maxHeight - minPanel).coerceAtLeast(200.dp)
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
            Box(Modifier.fillMaxWidth().height(sceneHeight)) {
                Image(painterResource(R.drawable.welcome_scene), null,
                    Modifier.fillMaxWidth().height((viewport * 0.76f).coerceAtMost(sceneHeight)).align(Alignment.BottomCenter),
                    contentScale = ContentScale.Crop, alignment = Alignment.BottomCenter)
            }
            Surface(Modifier.fillMaxWidth().heightIn(min = minPanel),
                shape = RoundedCornerShape(topStart = 32.dp, topEnd = 32.dp),
                color = MaterialTheme.colorScheme.background) {
                Column(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(
                    WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom
                )).padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (pending) Surface(color = MaterialTheme.colorScheme.secondaryContainer, shape = RoundedCornerShape(18.dp)) {
                        Row(Modifier.fillMaxWidth().padding(14.dp), verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            HomeIcon(R.drawable.ic_inbox)
                            Column {
                                Text(stringResource(R.string.shell_pending), fontWeight = FontWeight.Bold)
                                Text(stringResource(R.string.shell_review), style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                    val brand = @Composable { Text("Keyala", fontSize = 32.sp, lineHeight = 38.sp,
                        letterSpacing = (-1).sp, fontWeight = FontWeight.Bold) }
                    val tagline = @Composable { Text(stringResource(R.string.hero_title), fontSize = 15.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    if (wideType || viewport < 360.dp) Column { brand(); tagline() }
                    else Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        brand()
                        Spacer(Modifier.weight(1f))
                        tagline()
                    }
                    if (google) {
                        OutlinedButton(onClick = { vm.signIn("google") { json("id_token" to identity.google()) } },
                            enabled = !busy, modifier = Modifier.fillMaxWidth().heightIn(min = 50.dp),
                            colors = ButtonDefaults.outlinedButtonColors(containerColor = MaterialTheme.colorScheme.surface,
                                contentColor = MaterialTheme.colorScheme.onSurface)) {
                            Image(painterResource(R.drawable.signin_google), null, Modifier.size(20.dp))
                            Spacer(Modifier.width(10.dp))
                            Text(stringResource(R.string.shell_google))
                        }
                    }
                    if (passkey) WelcomeButton(stringResource(R.string.shell_passkey), !busy) {
                        vm.signIn("passkey") { api -> identity.passkey(api.call("POST", "/v1/auth/passkey/options").jsonObject) }
                    }
                    if (showOperator) {
                        TextButton(onClick = operator, enabled = !busy, modifier = Modifier.fillMaxWidth()) { Text(t(Text.OperatorLogin)) }
                    }
                    if (methods.isEmpty()) LinearProgressIndicator(Modifier.fillMaxWidth())
                    Spacer(Modifier.weight(1f))
                    val left = @Composable {
                        TextButton(onClick = scan, contentPadding = PaddingValues(6.dp)) {
                            HomeIcon(R.drawable.ic_scan)
                            Spacer(Modifier.width(5.dp))
                            Text(stringResource(R.string.shell_scan))
                        }
                        TextButton(onClick = code, contentPadding = PaddingValues(6.dp)) {
                            HomeIcon(R.drawable.ic_keyboard)
                            Spacer(Modifier.width(5.dp))
                            Text(stringResource(R.string.shell_code))
                        }
                    }
                    val right = @Composable {
                        IconButton(onClick = { scope.launch {
                            snackbar.currentSnackbarData?.dismiss()
                            snackbar.showSnackbar(info, duration = SnackbarDuration.Short)
                        } }) { HomeIcon(R.drawable.ic_info, info) }
                        IconButton(onClick = { settings = true }) { HomeIcon(R.drawable.ic_settings, stringResource(R.string.display_options)) }
                    }
                    if (wideType || viewport < 340.dp) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly) { left() }
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) { right() }
                    } else Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        left()
                        Spacer(Modifier.weight(1f))
                        right()
                    }
                }
            }
        }
    }
    if (settings) ModalBottomSheet(onDismissRequest = { settings = false },
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            AppearanceModes()
            AppearanceRow()
            Receipt {
                PrivacyDetails()
                HorizontalDivider()
                var help by remember { mutableStateOf(false) }
                TextButton(onClick = { help = !help }) { Text(stringResource(R.string.shell_help)) }
                if (help) {
                    Hint(stringResource(R.string.about_project))
                    ReportButton(vm)
                }
                HorizontalDivider()
                TextButton(onClick = { settings = false; serverPicker() }) { Text(t(Text.Server) + "  " + server) }
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}

@Composable private fun WelcomeButton(label: String, enabled: Boolean, onClick: () -> Unit) {
    OutlinedButton(onClick = onClick, enabled = enabled, modifier = Modifier.fillMaxWidth().heightIn(min = 50.dp),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurface),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)) {
        HomeIcon(R.drawable.ic_key)
        Spacer(Modifier.width(8.dp))
        Text(label, fontWeight = FontWeight.SemiBold)
    }
}
