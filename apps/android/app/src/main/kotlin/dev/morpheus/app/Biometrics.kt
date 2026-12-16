package dev.morpheus.app

import android.content.Context
import android.content.ContextWrapper
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity

/**
 * A locked chat opens with the phone's own screen lock (#935), not an app password: Android's
 * BiometricPrompt with BIOMETRIC_STRONG | DEVICE_CREDENTIAL, so the person uses their
 * fingerprint/face or falls back to the phone's PIN, pattern or password.
 *
 * Debug builds let the e2e bridge stand in for the system prompt (AppState.biometricResult /
 * biometricAvailable); release builds always ask Android.
 */
object Biometrics {
    private val allowed = BiometricManager.Authenticators.BIOMETRIC_STRONG or BiometricManager.Authenticators.DEVICE_CREDENTIAL

    /** Whether the phone has a screen lock the prompt can use; null/override only in debug builds' tests. */
    fun available(context: Context): Boolean {
        AppState.biometricAvailable?.let { return it }
        return BiometricManager.from(context).canAuthenticate(allowed) == BiometricManager.BIOMETRIC_SUCCESS
    }

    fun activityOf(context: Context): FragmentActivity? = when (context) {
        is FragmentActivity -> context
        is ContextWrapper -> activityOf(context.baseContext)
        else -> null
    }

    fun authenticate(activity: FragmentActivity, title: String, subtitle: String, onResult: (Boolean) -> Unit) {
        AppState.biometricPrompts++
        val forced = AppState.biometricResult
        if (forced != null) {
            activity.runOnUiThread { onResult(forced) }
            return
        }
        val prompt = BiometricPrompt(
            activity,
            ContextCompat.getMainExecutor(activity),
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = onResult(true)
                override fun onAuthenticationError(errorCode: Int, errString: CharSequence) = onResult(false)
                // A finger not recognised: the system sheet stays up for another try; it has not failed the whole prompt.
                override fun onAuthenticationFailed() = Unit
            },
        )
        prompt.authenticate(
            BiometricPrompt.PromptInfo.Builder()
                .setTitle(title)
                .setSubtitle(subtitle)
                .setAllowedAuthenticators(allowed)
                .build(),
        )
    }
}
