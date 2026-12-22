package io.keyala.android

import android.Manifest
import androidx.compose.foundation.border
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.Alignment
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.material3.Text
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.google.zxing.BarcodeFormat
import com.journeyapps.barcodescanner.BarcodeView
import com.journeyapps.barcodescanner.CameraPreview
import com.journeyapps.barcodescanner.DefaultDecoderFactory

internal fun scannedLink(value: String): String {
    val raw = value.trim()
    return pairingCode(raw)?.let { "keyala://connect/$it" } ?: raw
}

@Composable
internal fun ScannerHost(visible: Boolean, onClose: () -> Unit, manual: () -> Unit, receive: (String) -> Unit) {
    if (!visible) return
    val context = LocalContext.current
    val camera = Manifest.permission.CAMERA
    var allowed by remember { mutableStateOf(context.checkSelfPermission(camera) == PackageManager.PERMISSION_GRANTED) }
    var failed by remember { mutableStateOf(false) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        allowed = it
        failed = !it
    }
    LaunchedEffect(Unit) { if (!allowed) permission.launch(camera) }
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize(), color = Color(0xFF191A18), contentColor = Color.White) {
            Column(Modifier.safeDrawingPadding().padding(18.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                var torch by remember { mutableStateOf(false) }
                FlowTitle(stringResource(R.string.shell_scan_qr), onClose) {
                    if (allowed && !failed && context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_FLASH)) {
                        OutlinedButton(onClick = { torch = !torch }, colors = ButtonDefaults.outlinedButtonColors(contentColor = Color.White)) {
                            Text(stringResource(R.string.hub_flash))
                            if (torch) HomeIcon(R.drawable.ic_check)
                        }
                    }
                }
                if (failed) Text(stringResource(R.string.camera_unavailable))
                else if (allowed) {
                    val reader = remember { BarcodeView(context).apply {
                        decoderFactory = DefaultDecoderFactory(listOf(BarcodeFormat.QR_CODE))
                        addStateListener(object : CameraPreview.StateListener {
                            override fun cameraError(error: Exception) { failed = true }
                            override fun previewSized() {}
                            override fun previewStarted() {}
                            override fun previewStopped() {}
                            override fun cameraClosed() {}
                        })
                    } }
                    Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                        AndroidView(factory = { reader }, update = { it.setTorch(torch) }, modifier = Modifier.fillMaxSize())
                        Box(Modifier.fillMaxWidth(.8f).aspectRatio(1f).border(3.dp, Color.White, RoundedCornerShape(24.dp)))
                    }
                    LifecycleResumeEffect(reader) {
                        reader.decodeSingle { result ->
                            onClose()
                            receive(scannedLink(result.text))
                        }
                        reader.resume()
                        onPauseOrDispose { reader.stopDecoding(); reader.pause() }
                    }
                }
                FilledTonalButton(onClick = manual, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.shell_enter)) }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun CodeSheet(initial: String, server: String, close: () -> Unit, submit: (String) -> Unit) {
    var raw by remember(initial) { mutableStateOf(initial) }
    val focus = remember { androidx.compose.ui.focus.FocusRequester() }
    val code = couponCode(raw, server) ?: pairingCode(raw) ?: reviewLink(raw, server)?.let { raw }
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        BoxWithConstraints(Modifier.fillMaxWidth().imePadding().verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 12.dp)) {
            val field = @Composable { modifier: Modifier ->
                OutlinedTextField(raw, { raw = it }, modifier.focusRequester(focus),
                    label = { Text(stringResource(R.string.shell_enter)) }, singleLine = true,
                    keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Ascii))
            }
            val actions = @Composable { modifier: Modifier ->
                Row(modifier, horizontalArrangement = Arrangement.SpaceBetween) {
                    TextButton(onClick = close) { Text(t(Text.Cancel)) }
                    Button(onClick = { code?.let(submit) }, enabled = code != null) { Text(stringResource(R.string.agent_review)) }
                }
            }
            // Keep the field and both actions above a landscape keyboard.
            if (maxWidth >= 480.dp && androidx.compose.ui.platform.LocalDensity.current.fontScale <= 1.3f) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    field(Modifier.weight(1f))
                    actions(Modifier)
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    field(Modifier.fillMaxWidth())
                    actions(Modifier.fillMaxWidth())
                }
            }
            LaunchedEffect(Unit) { if (initial.isBlank()) focus.requestFocus() }
        }
    }
}
