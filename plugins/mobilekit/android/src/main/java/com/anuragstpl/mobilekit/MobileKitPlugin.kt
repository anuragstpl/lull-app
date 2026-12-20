package com.anuragstpl.mobilekit

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.graphics.Color
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.WebView
import android.widget.FrameLayout
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.gms.ads.AdRequest
import com.google.android.gms.ads.AdSize
import com.google.android.gms.ads.AdView
import com.google.android.gms.ads.MobileAds
import com.google.android.play.core.review.ReviewManagerFactory

@InvokeArg
class BannerArgs {
    var adUnitId: String = ""
    var background: String? = null
}

@InvokeArg
class BarsArgs {
    var dark: Boolean = false
}

@InvokeArg
class AwakeArgs {
    var on: Boolean = false
}

@InvokeArg
class PlaybackArgs {
    var title: String = ""
    var text: String = ""
}

@InvokeArg
class BrightnessArgs {
    var level: Float = -1f
}

/**
 * Native helpers for the app's web screens.
 *
 * The app draws edge to edge, so the screens need to know how much room the
 * status bar, navigation bar and banner take: that is the `layout` object
 * (`top`, `bottom`, `banner`, in CSS pixels), sent as an event whenever it changes.
 * The banner is a native AdMob view pinned above the navigation bar; the web
 * page leaves an empty strip of `banner` pixels for it.
 */
@TauriPlugin
class MobileKitPlugin(private val activity: Activity) : Plugin(activity) {
    private var bannerBox: FrameLayout? = null
    private var adView: AdView? = null
    private var adsStarted = false
    private var insetTop = 0
    private var insetBottom = 0
    private var bannerHeight = 0

    private val density: Float
        get() = activity.resources.displayMetrics.density

    override fun load(webView: WebView) {
        super.load(webView)
        PlaybackService.onStopPressed = {
            activity.runOnUiThread { trigger("notificationStop", JSObject()) }
        }
        ViewCompat.setOnApplyWindowInsetsListener(webView) { _, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            insetTop = bars.top
            insetBottom = bars.bottom
            bannerBox?.let { box ->
                (box.layoutParams as? FrameLayout.LayoutParams)?.let {
                    it.bottomMargin = insetBottom
                    box.layoutParams = it
                }
            }
            sendLayout()
            insets
        }
        webView.post { ViewCompat.requestApplyInsets(webView) }
    }

    private fun layout(): JSObject {
        val d = density
        val showing = bannerBox?.visibility == View.VISIBLE
        return JSObject().apply {
            put("top", insetTop / d)
            put("bottom", insetBottom / d)
            put("banner", if (showing) bannerHeight / d else 0f)
        }
    }

    private fun sendLayout() = trigger("layout", layout())

    @Command
    fun getLayout(invoke: Invoke) {
        activity.runOnUiThread { invoke.resolve(layout()) }
    }

    @Command
    fun showBanner(invoke: Invoke) {
        val args = invoke.parseArgs(BannerArgs::class.java)
        activity.runOnUiThread {
            try {
                if (!adsStarted) {
                    MobileAds.initialize(activity) {}
                    adsStarted = true
                }
                var box = bannerBox
                if (box == null) {
                    box = FrameLayout(activity)
                    val lp = FrameLayout.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT,
                        ViewGroup.LayoutParams.WRAP_CONTENT,
                        Gravity.BOTTOM
                    )
                    lp.bottomMargin = insetBottom
                    activity.findViewById<ViewGroup>(android.R.id.content).addView(box, lp)

                    val widthDp = (activity.resources.displayMetrics.widthPixels / density).toInt()
                    val size = AdSize.getCurrentOrientationAnchoredAdaptiveBannerAdSize(activity, widthDp)
                    val ad = AdView(activity)
                    ad.adUnitId = args.adUnitId
                    ad.setAdSize(size)
                    box.addView(
                        ad,
                        FrameLayout.LayoutParams(
                            ViewGroup.LayoutParams.WRAP_CONTENT,
                            ViewGroup.LayoutParams.WRAP_CONTENT,
                            Gravity.CENTER_HORIZONTAL
                        )
                    )
                    bannerHeight = size.getHeightInPixels(activity)
                    box.minimumHeight = bannerHeight
                    ad.loadAd(AdRequest.Builder().build())
                    bannerBox = box
                    adView = ad
                }
                args.background?.let { c -> runCatching { box.setBackgroundColor(Color.parseColor(c)) } }
                box.visibility = View.VISIBLE
                adView?.resume()
                sendLayout()
                invoke.resolve(layout())
            } catch (e: Exception) {
                invoke.reject(e.message ?: "Could not show the banner")
            }
        }
    }

    @Command
    fun hideBanner(invoke: Invoke) {
        activity.runOnUiThread {
            bannerBox?.visibility = View.GONE
            adView?.pause()
            sendLayout()
            invoke.resolve(layout())
        }
    }

    @Command
    fun setSystemBars(invoke: Invoke) {
        val args = invoke.parseArgs(BarsArgs::class.java)
        activity.runOnUiThread {
            val c = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
            c.isAppearanceLightStatusBars = !args.dark
            c.isAppearanceLightNavigationBars = !args.dark
            invoke.resolve()
        }
    }

    /**
     * Google Play's in-app review card. Google decides whether it actually appears
     * (it caps how often a person sees it), so this always resolves, shown or not.
     */
    @Command
    fun requestReview(invoke: Invoke) {
        activity.runOnUiThread {
            try {
                val manager = ReviewManagerFactory.create(activity)
                manager.requestReviewFlow().addOnCompleteListener { request ->
                    if (request.isSuccessful) {
                        manager.launchReviewFlow(activity, request.result)
                            .addOnCompleteListener { invoke.resolve() }
                    } else {
                        invoke.resolve()
                    }
                }
            } catch (e: Exception) {
                invoke.resolve()
            }
        }
    }

    @Command
    fun keepAwake(invoke: Invoke) {
        val args = invoke.parseArgs(AwakeArgs::class.java)
        activity.runOnUiThread {
            if (args.on) {
                activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            } else {
                activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
            invoke.resolve()
        }
    }

    /** iOS needs an audio session category; Android does not. */
    @Command
    fun setAudioMode(invoke: Invoke) {
        invoke.resolve()
    }

    /** Foreground service + notification while sound plays; see PlaybackService. */
    @Command
    fun startPlayback(invoke: Invoke) {
        val args = invoke.parseArgs(PlaybackArgs::class.java)
        PlaybackService.stopRequested = false
        try {
            PlaybackService.start(activity.applicationContext, args.title, args.text)
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject(e.message ?: "Could not start background playback")
        }
    }

    @Command
    fun updatePlayback(invoke: Invoke) = startPlayback(invoke)

    /** Called by the sound engine: was Stop pressed in the notification since last asked? */
    @Command
    fun consumeStop(invoke: Invoke) {
        val pressed = PlaybackService.stopRequested
        PlaybackService.stopRequested = false
        invoke.resolve(JSObject().apply { put("stop", pressed) })
    }

    @Command
    fun stopPlayback(invoke: Invoke) {
        PlaybackService.stop(activity.applicationContext)
        invoke.resolve()
    }

    /** The next alarm the user set in their clock app, if any (epoch milliseconds). */
    @Command
    fun nextAlarm(invoke: Invoke) {
        val am = activity.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        val next = am.nextAlarmClock
        invoke.resolve(JSObject().apply {
            if (next != null) put("at", next.triggerTime) else put("at", org.json.JSONObject.NULL)
        })
    }

    @Command
    fun setBrightness(invoke: Invoke) {
        val args = invoke.parseArgs(BrightnessArgs::class.java)
        activity.runOnUiThread {
            val lp = activity.window.attributes
            lp.screenBrightness = if (args.level < 0f) {
                WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
            } else {
                args.level.coerceIn(0.01f, 1f)
            }
            activity.window.attributes = lp
            invoke.resolve()
        }
    }

    /** Android 13+ asks before an app may show notifications; the playing notification needs it. */
    @Command
    fun askNotifications(invoke: Invoke) {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            ActivityCompat.requestPermissions(activity, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 4711)
        }
        invoke.resolve()
    }

    override fun onPause() {
        adView?.pause()
        super.onPause()
    }

    override fun onResume() {
        super.onResume()
        if (bannerBox?.visibility == View.VISIBLE) adView?.resume()
    }

    override fun onDestroy() {
        adView?.destroy()
        super.onDestroy()
    }
}
