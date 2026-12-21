package nl.g4d.girens.ui

import android.util.LruCache
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.key
import androidx.compose.runtime.produceState
import nl.g4d.girens.core.BridgeException

/**
 * What the server answered before, by what was asked. A page that is
 * come back to shows it at once, and where the user was in it, while the
 * server is asked again. Of one server: forgotten when another is used.
 */
object Answers {
    private val known = LruCache<String, Any>(400)

    @Suppress("UNCHECKED_CAST")
    fun <T : Any> get(what: String): T? = known.get(what) as T?

    fun put(what: String, answer: Any) {
        known.put(what, answer)
    }

    fun clear() = known.evictAll()
}

/**
 * The list the server gives for `what`: the one of last time at once,
 * then the new one. Asked again whenever one of `again` changes. Nothing
 * until there is an answer; empty when the server gives none.
 */
@Composable
fun <T> answered(what: String?, vararg again: Any?, ask: suspend () -> List<T>): State<List<T>?> = key(what) {
    produceState(what?.let { Answers.get<List<T>>(it) }, *again) {
        if (what == null) {
            value = null
            return@produceState
        }
        try {
            val answer = ask()
            Answers.put(what, answer)
            value = answer
        } catch (err: BridgeException) {
            // What was shown stays; without it there is nothing to wait for.
            if (value == null) value = emptyList()
        }
    }
}
