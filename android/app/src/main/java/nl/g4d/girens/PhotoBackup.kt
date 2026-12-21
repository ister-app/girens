package nl.g4d.girens

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.util.Log
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import nl.g4d.girens.core.AccountKind
import nl.g4d.girens.core.BridgeException
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit

/** How the backup of the photos of this device is doing. */
data class BackupStatus(
    val running: Boolean = false,
    val done: Int = 0,
    val of: Int = 0,
    /** When the last run ended, in milliseconds since 1970; 0 for never. */
    val lastRun: Long = 0,
    /** How many photos the last run could not send. */
    val failed: Int = 0,
    /** How many photos still wait. */
    val waiting: Int = 0,
    /** Why the last run did not start, when it did not. */
    val held: Held? = null,
)

/** What keeps a run of the backup from starting. */
enum class Held { NO_PERMISSION, NO_WIFI, NO_SERVER }

/** A photo or video of this device. */
private class Shot(val uri: Uri, val asset: String, val name: String, val takenMs: Long?, val mark: String)

/**
 * The backup of the photos and videos of this device to the Ister server
 * that was in use when the user switched it on. A run sends what was not
 * sent yet, newest first; the server knows a photo it has by its content
 * and takes none twice. Runs start when the app does, when the user asks,
 * and now and then by themselves, also when the app is not on screen.
 */
object PhotoBackup {
    private const val TAG = "girens-backup"
    private const val NOW = "photo-backup-now"
    private const val REGULAR = "photo-backup"

    private lateinit var kept: SharedPreferences
    private lateinit var index: File
    private val running = Mutex()

    /** What was sent: `asset:size:modified` of each, so that a changed photo goes again. */
    private val sent = HashSet<String>()

    private val shown = MutableStateFlow(BackupStatus())
    val status: StateFlow<BackupStatus> = shown

    fun start(context: Context) {
        kept = context.getSharedPreferences("photo-backup", Context.MODE_PRIVATE)
        index = File(context.filesDir, "photo-backup-sent")
        runCatching { index.forEachLine { if (it.isNotBlank()) sent.add(it) } }
        shown.value = BackupStatus(
            lastRun = kept.getLong("lastRun", 0),
            failed = kept.getInt("failed", 0),
            waiting = kept.getInt("waiting", 0),
        )
        if (enabled) schedule(context, now = true)
    }

    var enabled: Boolean
        get() = kept.getBoolean("enabled", false)
        private set(value) = kept.edit().putBoolean("enabled", value).apply()

    /** The account whose server the photos go to. */
    private var account: String?
        get() = kept.getString("account", null)
        set(value) = kept.edit().putString("account", value).apply()

    var wifiOnly: Boolean
        get() = kept.getBoolean("wifiOnly", true)
        private set(value) = kept.edit().putBoolean("wifiOnly", value).apply()

    var chargingOnly: Boolean
        get() = kept.getBoolean("chargingOnly", false)
        private set(value) = kept.edit().putBoolean("chargingOnly", value).apply()

    /** Switches the backup on, to the server of `account`, or off. */
    fun enable(context: Context, on: Boolean, account: String?) {
        enabled = on
        if (on) this.account = account
        schedule(context, now = on)
    }

    fun setWifiOnly(context: Context, on: Boolean) {
        wifiOnly = on
        schedule(context, now = false)
    }

    fun setChargingOnly(context: Context, on: Boolean) {
        chargingOnly = on
        schedule(context, now = false)
    }

    /** Whether the backup goes to the server of this account. */
    fun isFor(account: String?) = enabled && account != null && this.account == account

    /** The permissions the backup needs to see the photos of the device. */
    val permissions: Array<String>
        get() = if (Build.VERSION.SDK_INT >= 33) {
            arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
        } else {
            arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
        }

    fun permitted(context: Context) =
        permissions.all { context.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }

    /** Starts a run now, whatever the regular one waits for but Wi-Fi. */
    fun runNow(context: Context) = schedule(context, now = true)

    /** Brings the runs that start by themselves in line with what the user chose. */
    private fun schedule(context: Context, now: Boolean) {
        val work = WorkManager.getInstance(context)
        if (!enabled) {
            work.cancelUniqueWork(REGULAR)
            work.cancelUniqueWork(NOW)
            return
        }
        val network = if (wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED
        val regular = PeriodicWorkRequestBuilder<BackupWorker>(6, TimeUnit.HOURS)
            .setConstraints(
                Constraints.Builder().setRequiredNetworkType(network).setRequiresCharging(chargingOnly).build(),
            )
            .build()
        work.enqueueUniquePeriodicWork(REGULAR, ExistingPeriodicWorkPolicy.UPDATE, regular)
        if (now) {
            val once = OneTimeWorkRequestBuilder<BackupWorker>()
                .setConstraints(Constraints.Builder().setRequiredNetworkType(network).build())
                .build()
            work.enqueueUniqueWork(NOW, ExistingWorkPolicy.KEEP, once)
        }
    }

    private fun onWifi(context: Context): Boolean {
        val network = context.getSystemService(ConnectivityManager::class.java)
        val abilities = network.getNetworkCapabilities(network.activeNetwork) ?: return false
        return abilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    }

    /** The photos and videos of the device, newest first. */
    private fun shots(context: Context): List<Shot> {
        val found = ArrayList<Pair<Long, Shot>>()
        val columns = arrayOf(
            MediaStore.MediaColumns._ID,
            MediaStore.MediaColumns.DISPLAY_NAME,
            MediaStore.MediaColumns.SIZE,
            MediaStore.MediaColumns.DATE_TAKEN,
            MediaStore.MediaColumns.DATE_MODIFIED,
        )
        val kinds = listOf(
            "image" to MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
            "video" to MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
        )
        for ((kind, table) in kinds) {
            context.contentResolver.query(table, columns, null, null, null)?.use { rows ->
                while (rows.moveToNext()) {
                    val id = rows.getLong(0)
                    val size = rows.getLong(2)
                    if (size <= 0) continue
                    val modified = rows.getLong(4)
                    val taken = if (rows.isNull(3)) 0 else rows.getLong(3)
                    // A camera writes when the file changed in seconds.
                    val moment = if (taken > 0) taken else modified * 1000
                    val asset = "$kind-$id"
                    found.add(
                        moment to Shot(
                            ContentUris.withAppendedId(table, id),
                            asset,
                            rows.getString(1) ?: asset,
                            moment.takeIf { it > 0 },
                            "$asset:$size:$modified",
                        ),
                    )
                }
            }
        }
        return found.sortedByDescending { it.first }.map { it.second }
    }

    /** Sends one photo: read where it is, or from a copy when that cannot be done. */
    private suspend fun send(context: Context, shot: Shot) {
        val resolver = context.contentResolver
        val direct = try {
            resolver.openFileDescriptor(shot.uri, "r")?.use { opened ->
                Core.bridge.backupPhoto("/proc/self/fd/${opened.fd}", shot.name, shot.takenMs, shot.asset)
                true
            } ?: false
        } catch (err: BridgeException.Failed) {
            // The core could not read it there.
            false
        }
        if (direct) return
        val copy = File(File(context.cacheDir, "upload").apply { mkdirs() }, "backup")
        try {
            (resolver.openInputStream(shot.uri) ?: throw IOException("cannot read ${shot.uri}")).use { from ->
                copy.outputStream().use { from.copyTo(it) }
            }
            Core.bridge.backupPhoto(copy.path, shot.name, shot.takenMs, shot.asset)
        } finally {
            copy.delete()
        }
    }

    /**
     * Sends what was not sent yet. `stopped` ends it early. Whether the run
     * came to its end; one that did not is tried again by who started it.
     */
    suspend fun run(context: Context, stopped: () -> Boolean): Boolean {
        if (!enabled || !running.tryLock()) return true
        try {
            fun held(why: Held): Boolean {
                shown.value = shown.value.copy(running = false, held = why)
                return why != Held.NO_SERVER
            }
            if (!permitted(context)) return held(Held.NO_PERMISSION)
            if (wifiOnly && !onWifi(context)) return held(Held.NO_WIFI)
            val there = Core.connected() && Core.bridge.accounts().any {
                it.active && it.id == account && it.kind == AccountKind.ISTER
            }
            if (!there) return held(Held.NO_SERVER)

            val waiting = withContext(Dispatchers.IO) { shots(context).filter { it.mark !in sent } }
            shown.value = shown.value.copy(running = true, done = 0, of = waiting.size, held = null)
            var failed = 0
            var done = 0
            for (shot in waiting) {
                if (stopped() || !enabled || (wifiOnly && !onWifi(context))) break
                try {
                    send(context, shot)
                    sent.add(shot.mark)
                    withContext(Dispatchers.IO) { index.appendText(shot.mark + "\n") }
                } catch (err: BridgeException) {
                    Log.w(TAG, "a photo was not sent: ${err.message}")
                    failed++
                } catch (err: IOException) {
                    Log.w(TAG, "a photo could not be read: ${err.message}")
                    failed++
                } catch (err: SecurityException) {
                    failed++
                }
                done++
                shown.value = shown.value.copy(done = done)
            }
            val left = waiting.count { it.mark !in sent }
            val ended = System.currentTimeMillis()
            kept.edit().putLong("lastRun", ended).putInt("failed", failed).putInt("waiting", left).apply()
            shown.value = BackupStatus(lastRun = ended, failed = failed, waiting = left)
            return done == waiting.size
        } catch (err: BridgeException) {
            Log.w(TAG, "the backup stopped: ${err.message}")
            shown.value = shown.value.copy(running = false)
            return false
        } finally {
            running.unlock()
        }
    }
}

/** A run of the backup that the system starts, also without the app on screen. */
class BackupWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result =
        if (PhotoBackup.run(applicationContext) { isStopped }) Result.success() else Result.retry()
}
