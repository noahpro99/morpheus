package dev.morpheus.app.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import dev.morpheus.app.AppModel
import dev.morpheus.app.sentence
import kotlinx.coroutines.launch

/**
 * QR scanner sheet: scans the Morpheus Desktop QR code and prompts to authorize login (#746, #272).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QrLoginSheet(app: AppModel, onClose: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    var hasCameraPermission by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
        )
    }
    val permissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission()
    ) { granted ->
        hasCameraPermission = granted
    }

    var pendingQrBytes by remember { mutableStateOf<ByteArray?>(null) }
    var manualText by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var cameraError by remember { mutableStateOf<String?>(null) }

    // A code the camera sees (or the e2e bridge's frame) asks for the check code, unless one is being asked already.
    DisposableEffect(Unit) {
        QrScanBus.attach { bytes -> if (pendingQrBytes == null && !busy) pendingQrBytes = bytes }
        onDispose { QrScanBus.attach(null) }
    }

    ModalBottomSheet(
        onDismissRequest = onClose,
        sheetState = state,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = Space.lg, vertical = Space.sm)
                .testTag("qr-login-sheet"),
            verticalArrangement = Arrangement.spacedBy(Space.md),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                t("Scan Desktop QR Code"),
                Modifier.testTag("qr-login-title"),
                style = MaterialTheme.typography.titleLarge,
            )
            Text(
                t("Point your camera at the QR code shown on Morpheus Desktop."),
                Modifier.testTag("qr-login-description"),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
            )

            // Viewfinder box
            Box(
                Modifier
                    .size(240.dp)
                    .clip(RoundedCornerShape(Radius.lg))
                    .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                    .border(2.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(Radius.lg))
                    .testTag("qr-camera-viewfinder"),
                contentAlignment = Alignment.Center,
            ) {
                if (hasCameraPermission && cameraError == null) {
                    QrCameraPreview(Modifier.fillMaxSize()) { cameraError = it }
                } else if (cameraError != null) {
                    Text(
                        t("The camera could not be opened. Paste the code below instead."),
                        Modifier.padding(Space.md).testTag("qr-camera-error"),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodySmall,
                    )
                } else {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(Space.sm),
                    ) {
                        Button(
                            { permissionLauncher.launch(Manifest.permission.CAMERA) },
                            Modifier.testTag("request-camera-permission"),
                        ) {
                            Text(t("Enable camera"))
                        }
                    }
                }
            }

            // Manual or automated test input
            OutlinedTextField(
                manualText,
                { manualText = it },
                Modifier
                    .fillMaxWidth()
                    .testTag("qr-manual-input"),
                singleLine = true,
                label = { Text(t("Or paste QR code data")) },
            )

            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(Space.sm, Alignment.End),
            ) {
                OutlinedButton({ onClose() }, Modifier.testTag("qr-scanner-close")) {
                    Text(t("Cancel"))
                }
                Button(
                    {
                        val bytes = manualText.toByteArray(Charsets.ISO_8859_1)
                        if (bytes.isNotEmpty()) {
                            pendingQrBytes = bytes
                        }
                    },
                    Modifier.testTag("qr-submit-scan"),
                    enabled = manualText.isNotBlank(),
                ) {
                    Text(t("Scan"))
                }
            }

            // Space at the bottom
            Box(Modifier.height(Space.sm))
        }
    }

    // Confirmation prompt: "Allow Morpheus Desktop login?" with check code
    val scanned = pendingQrBytes
    if (scanned != null) {
        val checkCode = remember(scanned) {
            try {
                app.morpheus.desktopQrCheckCode(scanned)
            } catch (_: Exception) {
                "0000"
            }
        }
        ConfirmDialog(
            title = t("Allow Morpheus Desktop login?"),
            text = t("Confirm the check code matches your desktop: %{code}").replace("%{code}", checkCode),
            textTag = "qr-login-check-code",
            confirm = t("Allow"),
            confirmTag = "confirm-desktop-login",
            onConfirm = {
                val bytes = scanned
                pendingQrBytes = null
                busy = true
                scope.launch {
                    try {
                        app.morpheus.grantDesktopLogin(bytes)
                        Toasts.say(t("Desktop login authorized"), "desktop-login-success")
                        onClose()
                    } catch (e: Exception) {
                        Toasts.say(e.sentence(), "desktop-login-error", long = true)
                    } finally {
                        busy = false
                    }
                }
            },
            onDismiss = { pendingQrBytes = null },
            dismiss = t("Cancel"),
            confirmEnabled = !busy,
        )
    }
}
