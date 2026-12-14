package io.keyala.android

import android.Manifest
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
    Dialog(onDismissRequest = onClose) {
        Surface(shape = MaterialTheme.shapes.extraLarge) {
            Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Headline(t(Text.Scan))
                if (failed) Hint(stringResource(R.string.camera_unavailable))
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
                    AndroidView(factory = { reader }, modifier = Modifier.weight(1f, false).fillMaxWidth().aspectRatio(1f))
                    LifecycleResumeEffect(reader) {
                        reader.decodeSingle { result ->
                            onClose()
                            receive(scannedLink(result.text))
                        }
                        reader.resume()
                        onPauseOrDispose { reader.stopDecoding(); reader.pause() }
                    }
                }
                Action(Text.EnterCode, action = manual)
                TextButton(onClick = onClose) { Text(t(Text.Cancel)) }
            }
        }
    }
}
