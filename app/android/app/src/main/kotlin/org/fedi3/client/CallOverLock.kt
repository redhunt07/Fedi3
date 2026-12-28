package org.fedi3.client

import android.app.Activity
import android.app.KeyguardManager
import android.graphics.Color
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager

/**
 * Shows a call above the lock screen, and nothing else of the app.
 *
 * From the moment a call arrives on a locked phone the activity may appear
 * there, under a cover. Dart lifts the cover when the page of the call fills
 * the screen, and leaves when that page goes away: from then on the phone has
 * to be unlocked, as for any other app.
 */
internal class CallOverLock(private val activity: Activity) {
    private val main = Handler(Looper.getMainLooper())
    private val giveUp = Runnable { leave() }
    private val uncover = Runnable { removeCover() }
    private var cover: View? = null
    private var over = false

    private val locked: Boolean
        get() = activity.getSystemService(KeyguardManager::class.java).isKeyguardLocked

    /** A call arrives: its page is not there yet. */
    fun expect() {
        val inUse = !locked && activity.getSystemService(PowerManager::class.java).isInteractive
        if (over || inUse) return
        over = true
        addCover()
        allow(true)
        // Without a page to show, such as when the caller gave up meanwhile.
        main.postDelayed(giveUp, PAGE_WITHIN_MS)
    }

    /** The page of the call fills the screen. */
    fun show() {
        if (!over) return
        main.removeCallbacks(giveUp)
        removeCover()
    }

    /** The page of the call changes, and the app could be seen in between. */
    fun hide() {
        if (!over) return
        if (locked) addCover()
        main.removeCallbacks(giveUp)
        main.postDelayed(giveUp, PAGE_WITHIN_MS)
    }

    /** The page of the call is gone. */
    fun leave() {
        if (!over) return
        over = false
        main.removeCallbacks(giveUp)
        if (locked) addCover()
        allow(false)
        // The lock screen needs a moment to come back in front.
        if (locked) main.postDelayed(uncover, LOCK_BACK_MS) else removeCover()
    }

    fun dispose() {
        main.removeCallbacks(giveUp)
        main.removeCallbacks(uncover)
    }

    private fun allow(on: Boolean) {
        val window = activity.window
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            activity.setShowWhenLocked(on)
            activity.setTurnScreenOn(on)
        } else {
            @Suppress("DEPRECATION")
            val flags = WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or
                WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON
            if (on) window.addFlags(flags) else window.clearFlags(flags)
        }
        // The screen stays on while it rings; a call decides for itself.
        val awake = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        if (on) window.addFlags(awake) else window.clearFlags(awake)
    }

    private fun addCover() {
        main.removeCallbacks(uncover)
        if (cover != null) return
        val view = View(activity).apply {
            setBackgroundColor(Color.BLACK)
            // Touches must not reach the page below.
            isClickable = true
        }
        val fill = ViewGroup.LayoutParams.MATCH_PARENT
        activity.addContentView(view, ViewGroup.LayoutParams(fill, fill))
        cover = view
    }

    private fun removeCover() {
        cover?.let { (it.parent as? ViewGroup)?.removeView(it) }
        cover = null
    }

    private companion object {
        const val PAGE_WITHIN_MS = 25_000L
        const val LOCK_BACK_MS = 1_000L
    }
}
