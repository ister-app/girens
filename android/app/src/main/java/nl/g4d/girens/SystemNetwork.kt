package nl.g4d.girens

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.Proxy
import android.os.Build
import android.os.Process
import android.system.Os
import android.util.Base64
import android.util.Log
import androidx.core.content.ContextCompat
import nl.g4d.girens.core.goThroughProxy
import java.io.File
import java.security.KeyStore

/**
 * What Android knows of the network and tells only an application: which
 * certificate authorities are trusted, and which proxy leads outside. The
 * core opens its own connections, so it is told both.
 */
object SystemNetwork {
    /**
     * Writes down the certificate authorities Android trusts, for the core
     * to check the certificate of a server against: those of the system
     * the user left on, and the ones the user added. Before the core
     * starts, which reads them once.
     */
    fun trust(context: Context) {
        runCatching {
            val file = context.filesDir.resolve("authorities.pem")
            val told = context.filesDir.resolve("authorities.mark")
            // Asking Android for all of them takes a tenth of a second,
            // which is not spent on a start when none of them changed.
            val mark = mark()
            if (mark == null || !file.exists() || runCatching { told.readText() }.getOrNull() != mark) {
                told.delete()
                write(file, context.filesDir.resolve("authorities.pem.tmp"))
                if (mark != null) told.writeText(mark)
            }
            Os.setenv("SSL_CERT_FILE", file.path, true)
        }.onFailure {
            // The core then looks where Android keeps those of the system.
            Log.w("girens", "The certificate authorities of the user are not read: $it")
        }
    }

    private fun write(file: File, partial: File) {
        val store = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
        var written = 0
        partial.bufferedWriter(Charsets.US_ASCII).use { out ->
            for (alias in store.aliases()) {
                val authority = store.getCertificate(alias)?.encoded ?: continue
                out.write("-----BEGIN CERTIFICATE-----\n")
                for (line in Base64.encodeToString(authority, Base64.NO_WRAP).chunked(64)) {
                    out.write(line)
                    out.write("\n")
                }
                out.write("-----END CERTIFICATE-----\n")
                written++
            }
        }
        check(written > 0) { "Android names no certificate authorities" }
        check(partial.renameTo(file)) { "the file could not be put in place" }
    }

    /**
     * What tells one set of certificate authorities from the next without
     * reading them: the files Android keeps them in, which are those of
     * the system, the ones the user added and the ones the user switched
     * off. `null` when the ones of the system are not where they are
     * expected.
     */
    private fun mark(): String? {
        val system = listOf("/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts")
            .firstNotNullOfOrNull { dir -> File(dir).list()?.takeIf { it.isNotEmpty() } }
            ?: return null
        val user = Process.myUid() / 100_000
        fun changed(dir: String) = File("/data/misc/user/$user/$dir").listFiles().orEmpty()
            .map { "${it.name} ${it.length()} ${it.lastModified()}" }
            .sorted()
        return buildString {
            appendLine(Build.FINGERPRINT)
            appendLine(system.sorted().joinToString(" "))
            appendLine(changed("cacerts-added").joinToString(", "))
            appendLine(changed("cacerts-removed").joinToString(", "))
        }
    }

    /**
     * Tells the core which proxy Android has requests go through, now and
     * whenever that changes. After the core was told where it is.
     */
    fun followProxy(context: Context) {
        val network = context.getSystemService(ConnectivityManager::class.java)
        fun tell() {
            // With a script that chooses the proxy, this is a proxy on the
            // device itself that runs it.
            val proxy = network.defaultProxy
            goThroughProxy(
                proxy?.host,
                (proxy?.port ?: 0).coerceIn(0, 65535).toUShort(),
                proxy?.exclusionList?.toList() ?: emptyList(),
            )
        }
        tell()
        ContextCompat.registerReceiver(
            context,
            object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) = tell()
            },
            IntentFilter(Proxy.PROXY_CHANGE_ACTION),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
    }
}
