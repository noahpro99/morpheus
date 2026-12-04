package dev.morpheus.app

/**
 * The custom-scheme redirect for single sign-on (#686).
 *
 * Android pauses/freezes an app in the background while the external browser is in front; a homeserver's
 * `http://127.0.0.1:<port>` redirect back to a loopback server would stall, and matrix.org's compat SSO would
 * expire. Instead the homeserver redirects to [URL] (`morpheus://sso`), which Android delivers to `MainActivity`
 * as a `VIEW` intent (registered in AndroidManifest.xml); the `loginToken` query parameter completes the login
 * (`morpheus.loginToken`). No loopback server is needed.
 */
object SsoRedirect {
    /** The custom scheme registered in AndroidManifest.xml. */
    const val SCHEME = "morpheus"

    /** The host of the SSO redirect. */
    const val HOST = "sso"

    /** The redirect URL handed to the homeserver (`redirectUrl`): `morpheus://sso`. */
    const val URL = "morpheus://sso"

    /** The query parameter carrying the login token back. */
    const val LOGIN_TOKEN_PARAM = "loginToken"

    /** Is `url` our SSO redirect (`morpheus://sso...`)? */
    fun isSsoRedirect(url: String): Boolean {
        val scheme = schemeOf(url) ?: return false
        val host = hostOf(url) ?: return false
        return scheme.equals(SCHEME, ignoreCase = true) && host.equals(HOST, ignoreCase = true)
    }

    /** The `loginToken` query parameter of an SSO redirect, or null when `url` is not one / has none. */
    fun loginToken(url: String): String? {
        if (!isSsoRedirect(url)) return null
        val query = queryOf(url) ?: return null
        for (pair in query.split('&')) {
            if (pair.isEmpty()) continue
            val name = pair.substringBefore('=')
            if (name == LOGIN_TOKEN_PARAM) {
                val value = pair.substringAfter('=', "")
                if (value.isEmpty()) return null
                return decode(value)
            }
        }
        return null
    }

    /** Parse with the platform URI parser when available, falling back to a manual read. */
    private fun schemeOf(url: String): String? {
        try {
            val parsed = android.net.Uri.parse(url)
            parsed.scheme?.let { return it }
        } catch (_: Exception) {
            // fall through to manual parsing
        }
        val colon = url.indexOf(':')
        if (colon <= 0) return null
        return url.substring(0, colon)
    }

    private fun hostOf(url: String): String? {
        try {
            val parsed = android.net.Uri.parse(url)
            parsed.host?.let { return it }
        } catch (_: Exception) {
            // fall through to manual parsing
        }
        // scheme://host[:port]/path...
        val afterScheme = url.substringAfter("://", "")
        if (afterScheme.isEmpty()) return null
        val authority = afterScheme.substringBefore('/').substringBefore('?').substringBefore('#')
        val hostPort = authority.substringAfter('@')
        val host = if (hostPort.startsWith("[")) hostPort.substringAfter('[').substringBefore(']') else hostPort.substringBefore(':')
        return host.ifEmpty { null }
    }

    private fun queryOf(url: String): String? {
        try {
            android.net.Uri.parse(url).encodedQuery?.let { return it.ifEmpty { null } }
        } catch (_: Exception) {
            // fall through to manual parsing
        }
        val q = url.indexOf('?')
        if (q < 0) return null
        return url.substring(q + 1).substringBefore('#').ifEmpty { null }
    }

    /** Percent-decode a query value (`+` is a space in form encoding). */
    private fun decode(value: String): String {
        try {
            return android.net.Uri.decode(value.replace("+", "%20"))
        } catch (_: Exception) {
            return value
        }
    }
}
