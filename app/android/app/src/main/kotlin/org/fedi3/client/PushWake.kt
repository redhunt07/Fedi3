package org.fedi3.client

import android.content.Context
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.util.UUID
import org.json.JSONException
import org.json.JSONObject
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.UnifiedPush
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage

/**
 * Receives the wakeups of the relay, through Google or an app of UnifiedPush.
 *
 * A wakeup only says that there is something to read: [KeepAliveService] starts,
 * fetches it from the relay, shows it and stops by itself.
 */
class PushWakeService : PushService() {
    override fun onMessage(message: PushMessage, instance: String) {
        if (instance != PushWake.scope(this) || !isWakeup(message.content)) return
        PushWake.arrived(this)
        KeepAliveService.wake(this)
    }

    override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
        if (instance == PushWake.scope(this)) PushWake.saveEndpoint(this, endpoint)
    }

    override fun onRegistrationFailed(reason: FailedReason, instance: String) {
        if (instance == PushWake.scope(this)) PushWake.lost(this, reason.name)
    }

    override fun onUnregistered(instance: String) {
        if (instance == PushWake.scope(this)) PushWake.lost(this, "UNREGISTERED")
    }

    private fun isWakeup(content: ByteArray): Boolean =
        try {
            content.size <= 4096 && JSONObject(String(content)).optString("event") == "sync"
        } catch (_: JSONException) {
            false
        }
}

/** How this phone is woken up, and whether that is known to work. */
object PushWake {
    private const val CHANNEL_NAME = "org.fedi3.client/push"
    private const val PREFS = "fedi3_push"
    private const val KEY_CHOICE = "choice"
    private const val KEY_INSTALLATION = "installation"
    private const val KEY_SCOPE = "scope"
    private const val KEY_VAPID = "vapid"
    private const val KEY_DISTRIBUTOR = "distributor"
    private const val KEY_ENDPOINT = "endpoint"
    private const val KEY_PUBLIC = "pub_key"
    private const val KEY_AUTH = "auth"
    private const val KEY_ON_RELAY = "on_relay"
    private const val KEY_PROVEN = "proven"
    private const val KEY_FAILURE = "failure"

    /** The choices that are not the package of an app of UnifiedPush. */
    private const val GOOGLE = "google"

    private var channel: MethodChannel? = null
    private var listener: BinaryMessenger? = null
    private val main = Handler(Looper.getMainLooper())

    private fun prefs(context: Context): SharedPreferences =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun scope(context: Context): String? = prefs(context).getString(KEY_SCOPE, null)

    /**
     * Whether a wakeup has really arrived with the address the relay has now. Until
     * then the service keeps waiting for news by itself.
     */
    fun works(context: Context): Boolean = prefs(context).run {
        getBoolean(KEY_ON_RELAY, false) && getBoolean(KEY_PROVEN, false)
    }

    fun listen(context: Context, messenger: BinaryMessenger) {
        val app = context.applicationContext
        listener = messenger
        channel = MethodChannel(messenger, CHANNEL_NAME).apply {
            setMethodCallHandler { call, result -> onCall(app, call, result) }
        }
    }

    /**
     * Android can open the new interface before it closes the old one: the end of
     * the old must not cut off the new.
     */
    fun stopListening(messenger: BinaryMessenger) {
        if (messenger !== listener) return
        listener = null
        channel?.setMethodCallHandler(null)
        channel = null
    }

    private fun onCall(context: Context, call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "state" -> result.success(state(context))
            "choose" -> {
                prefs(context).edit().putString(KEY_CHOICE, call.arguments as String).apply()
                result.success(null)
            }
            "register" -> try {
                register(
                    context,
                    scope = call.argument<String>("scope")!!,
                    vapid = call.argument<String>("vapid")!!,
                    distributor = call.argument<String>("distributor")!!
                )
                result.success(null)
            } catch (error: UnifiedPush.VapidNotValidException) {
                result.error("vapid", error.message, null)
            }
            "onRelay" -> {
                // The address may have changed while the relay was answering.
                if (call.arguments == prefs(context).getString(KEY_ENDPOINT, null)) {
                    prefs(context).edit().putBoolean(KEY_ON_RELAY, true).apply()
                }
                result.success(null)
            }
            "unregister" -> {
                clear(context)
                result.success(null)
            }
            else -> result.notImplemented()
        }
    }

    private fun state(context: Context): Map<String, Any?> {
        val prefs = prefs(context)
        if (!prefs.contains(KEY_INSTALLATION)) {
            // Up to 1.0.1 push was off unless the user picked an app of UnifiedPush.
            val before = UnifiedPush.getSavedDistributor(context)
            prefs.edit()
                .putString(KEY_INSTALLATION, UUID.randomUUID().toString())
                .putString(KEY_CHOICE, before ?: GOOGLE)
                .apply()
            if (before != null) UnifiedPush.removeDistributor(context)
        }
        val found = UnifiedPush.getDistributors(context)
        val packages = context.packageManager
        return mapOf(
            "installation" to prefs.getString(KEY_INSTALLATION, null),
            "choice" to prefs.getString(KEY_CHOICE, GOOGLE),
            // The connector lists this app only on a phone with the services of Google.
            "google" to (context.packageName in found),
            "self" to context.packageName,
            "apps" to found.filter { it != context.packageName }.associateWith {
                try {
                    packages.getApplicationLabel(packages.getApplicationInfo(it, 0)).toString()
                } catch (_: PackageManager.NameNotFoundException) {
                    it
                }
            },
            "endpoint" to prefs.getString(KEY_ENDPOINT, null),
            "pub_key" to prefs.getString(KEY_PUBLIC, null),
            "auth" to prefs.getString(KEY_AUTH, null),
            "failure" to prefs.getString(KEY_FAILURE, null),
            "works" to works(context)
        )
    }

    private fun register(context: Context, scope: String, vapid: String, distributor: String) {
        val prefs = prefs(context)
        val same = prefs.getString(KEY_SCOPE, null) == scope &&
            prefs.getString(KEY_VAPID, null) == vapid &&
            prefs.getString(KEY_DISTRIBUTOR, null) == distributor
        if (!same) {
            clear(context)
            prefs.edit()
                .putString(KEY_SCOPE, scope)
                .putString(KEY_VAPID, vapid)
                .putString(KEY_DISTRIBUTOR, distributor)
                .apply()
            UnifiedPush.saveDistributor(context, distributor)
        }
        // Also when nothing changed: the answer is the address in use now.
        UnifiedPush.register(context, scope, "Fedi3", vapid)
    }

    private fun clear(context: Context) {
        UnifiedPush.removeDistributor(context)
        prefs(context).edit().apply {
            for (key in listOf(
                KEY_SCOPE, KEY_VAPID, KEY_DISTRIBUTOR, KEY_ENDPOINT, KEY_PUBLIC, KEY_AUTH,
                KEY_ON_RELAY, KEY_PROVEN, KEY_FAILURE
            )) remove(key)
        }.apply()
    }

    fun saveEndpoint(context: Context, endpoint: PushEndpoint) {
        val prefs = prefs(context)
        if (prefs.getString(KEY_ENDPOINT, null) == endpoint.url &&
            prefs.getString(KEY_PUBLIC, null) == endpoint.pubKeySet?.pubKey
        ) return
        prefs.edit()
            .putString(KEY_ENDPOINT, endpoint.url)
            .putString(KEY_PUBLIC, endpoint.pubKeySet?.pubKey)
            .putString(KEY_AUTH, endpoint.pubKeySet?.auth)
            .remove(KEY_ON_RELAY)
            .remove(KEY_PROVEN)
            .remove(KEY_FAILURE)
            .apply()
        changed(context)
    }

    fun arrived(context: Context) {
        if (prefs(context).getBoolean(KEY_PROVEN, false)) return
        prefs(context).edit().putBoolean(KEY_PROVEN, true).apply()
        changed(context)
    }

    fun lost(context: Context, reason: String) {
        prefs(context).edit()
            .putString(KEY_FAILURE, reason)
            .remove(KEY_ENDPOINT)
            .remove(KEY_ON_RELAY)
            .remove(KEY_PROVEN)
            .apply()
        changed(context)
    }

    /**
     * Tells the interface. When it is closed the service goes back to waiting by
     * itself, if Android lets it start, until the app is opened again.
     */
    private fun changed(context: Context) {
        main.post {
            val open = channel
            if (open != null) open.invokeMethod("changed", null)
            else if (!works(context)) KeepAliveService.wake(context)
        }
    }
}
