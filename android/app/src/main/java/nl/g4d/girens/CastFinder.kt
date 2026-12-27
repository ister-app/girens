package nl.g4d.girens

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * Looks for Chromecasts, and what else receives Google Cast, on the network.
 * An application may only listen there through the system, so this does the
 * looking and hands what it finds to the core, which plays on them.
 */
class CastFinder(context: Context, private val scope: CoroutineScope) {
    private val nsd = context.applicationContext.getSystemService(NsdManager::class.java)
    private var listener: NsdManager.DiscoveryListener? = null

    /** The system resolves one at a time: the others wait here. */
    private val waiting = ArrayDeque<NsdServiceInfo>()
    private var resolving = false

    fun start() {
        if (listener != null || nsd == null) return
        val made = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(type: String) {}
            override fun onDiscoveryStopped(type: String) {}
            override fun onStartDiscoveryFailed(type: String, code: Int) {
                Log.w("girens", "could not look for Chromecasts: $code")
                listener = null
            }
            override fun onStopDiscoveryFailed(type: String, code: Int) {}
            override fun onServiceFound(found: NsdServiceInfo) {
                synchronized(waiting) { waiting.addLast(found) }
                resolveNext()
            }
            override fun onServiceLost(lost: NsdServiceInfo) {
                val id = lost.serviceName ?: return
                scope.launch { runCatching { Core.bridge.receiverLost(id) } }
            }
        }
        listener = made
        runCatching { nsd.discoverServices(TYPE, NsdManager.PROTOCOL_DNS_SD, made) }
            .onFailure { listener = null }
    }

    fun stop() {
        val made = listener ?: return
        listener = null
        synchronized(waiting) { waiting.clear() }
        runCatching { nsd?.stopServiceDiscovery(made) }
    }

    private fun resolveNext() {
        val next = synchronized(waiting) {
            if (resolving) return
            val next = waiting.removeFirstOrNull() ?: return
            resolving = true
            next
        }
        val done = {
            synchronized(waiting) { resolving = false }
            resolveNext()
        }
        @Suppress("DEPRECATION")
        runCatching {
            nsd?.resolveService(next, object : NsdManager.ResolveListener {
                override fun onResolveFailed(info: NsdServiceInfo, code: Int) = done()
                override fun onServiceResolved(info: NsdServiceInfo) {
                    hand(info)
                    done()
                }
            })
        }.onFailure { done() }
    }

    private fun hand(info: NsdServiceInfo) {
        val id = info.serviceName ?: return
        @Suppress("DEPRECATION")
        val host = info.host?.hostAddress ?: return
        val text = { key: String -> info.attributes[key]?.toString(Charsets.UTF_8).orEmpty() }
        val (name, model, port) = Triple(text("fn"), text("md"), info.port)
        scope.launch {
            runCatching { Core.bridge.receiverFound(id, name, model, host, port.toUShort()) }
        }
    }

    private companion object {
        const val TYPE = "_googlecast._tcp"
    }
}
