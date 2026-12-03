package fr.jolannrt.aetherplay

import android.content.Context
import fr.jolannrt.aetherplay.bt.HidGamepad
import fr.jolannrt.aetherplay.net.Discovery
import fr.jolannrt.aetherplay.net.Link
import fr.jolannrt.aetherplay.pad.PadState

/**
 * The links to the computer, kept for the whole life of the app process
 * (ControllerService keeps it alive): switching apps or locking the phone
 * no longer drops the Bluetooth controller nor the Wi-Fi link.
 */
object Controller {
    lateinit var discovery: Discovery
        private set
    lateinit var hid: HidGamepad
        private set
    /** Game info over Bluetooth, beside the controller (no Wi-Fi needed). */
    lateinit var btLink: fr.jolannrt.aetherplay.bt.BtLink
        private set
    /** Game info through the RomM server (Bluetooth-only use). */
    lateinit var relay: fr.jolannrt.aetherplay.net.ServerRelay
        private set
    val link = Link()
    private var ready = false

    /** One way to the computer at a time: both at once gave two players and mixed inputs. */
    enum class Mode { WIFI, BLUETOOTH }

    private lateinit var prefs: android.content.SharedPreferences
    private val _mode = kotlinx.coroutines.flow.MutableStateFlow(Mode.WIFI)
    val mode: kotlinx.coroutines.flow.StateFlow<Mode> = _mode

    /**
     * Wi-Fi: no Bluetooth controller is announced. Bluetooth: no Wi-Fi link.
     * Starting Bluetooth needs permissions, so the activity does that part.
     */
    fun setMode(mode: Mode) {
        if (!ready) return
        prefs.edit().putString("mode", mode.name).apply()
        _mode.value = mode
        when (mode) {
            Mode.WIFI -> {
                hid.stop()
                btLink.stop()
                relay.setActive(false)
                discovery.start()
            }
            Mode.BLUETOOTH -> {
                link.disconnect()
                discovery.stop()
            }
        }
    }

    fun init(context: Context) {
        if (ready) return
        val app = context.applicationContext
        prefs = app.getSharedPreferences("link", Context.MODE_PRIVATE)
        // Saved choice; first start: Wi-Fi (fixed player numbers, menus).
        _mode.value = prefs.getString("mode", null)?.let { runCatching { Mode.valueOf(it) }.getOrNull() } ?: Mode.WIFI
        discovery = Discovery(app)
        hid = HidGamepad(app)
        btLink = fr.jolannrt.aetherplay.bt.BtLink(app)
        relay = fr.jolannrt.aetherplay.net.ServerRelay(app)
        ready = true
    }

    /** The input goes through the chosen link only. */
    fun send(state: PadState) {
        when (_mode.value) {
            Mode.BLUETOOTH -> hid.send(state)
            Mode.WIFI -> link.sendPad(state, false)
        }
    }

    fun shutdown() {
        if (!ready) return
        discovery.stop()
        hid.stop()
        btLink.stop()
        link.disconnect()
    }
}
