package app.bennovel.systembars

import android.app.Activity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import app.tauri.Logger
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class ImmersiveArgs {
  var on: Boolean = false
}

/** Hides the status and navigation bars for full-screen reading; a swipe from the edge shows them for a moment. */
@TauriPlugin
class SystemBarsPlugin(private val activity: Activity) : Plugin(activity) {

  @Command
  fun setImmersive(invoke: Invoke) {
    val on = try {
      invoke.parseArgs(ImmersiveArgs::class.java).on
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: "Bad arguments")
      return
    }
    // Window changes belong on the UI thread.
    activity.runOnUiThread {
      try {
        val window = activity.window
        val bars = WindowCompat.getInsetsController(window, window.decorView)
        if (on) {
          bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
          bars.hide(WindowInsetsCompat.Type.systemBars())
        } else {
          bars.show(WindowInsetsCompat.Type.systemBars())
        }
        invoke.resolve(JSObject())
      } catch (ex: Exception) {
        val message = ex.message ?: "Cannot change the system bars"
        Logger.error(message)
        invoke.reject(message)
      }
    }
  }
}
