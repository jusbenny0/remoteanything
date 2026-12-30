package io.github.jusbenny0.remoteanything

import android.annotation.SuppressLint
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
import android.view.inputmethod.EditorInfo
import android.webkit.ValueCallback
import android.webkit.WebStorage
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.addCallback
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.core.graphics.ColorUtils
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsCompat.Type
import androidx.lifecycle.Lifecycle
import java.io.IOException
import java.net.Inet4Address
import java.net.InetAddress
import java.util.concurrent.Executors

/** Either the page of the computer, or one plain screen above it. */
class MainActivity : ComponentActivity(), Client.Events {
    private val worker = Executors.newCachedThreadPool()
    private val clock = Handler(Looper.getMainLooper())
    private lateinit var store: Store
    private lateinit var wake: Wake
    private lateinit var root: FrameLayout
    private lateinit var panel: ScrollView
    private var client: Client? = null
    private var isLost = false
    /** Counts what the person started, so that late answers of the network are dropped. */
    private var turn = 0
    /** Where Back leads from the plain screen, if not out of the app. */
    private var onBack: (() -> Unit)? = null
    private var choosing: ValueCallback<Array<Uri>>? = null

    private val scan = registerForActivityResult(StartActivityForResult()) { result ->
        result.data?.getStringExtra(ScanActivity.LINK)?.let(Invitation::parse)?.let { meet(it, isOwn = true) }
    }

    private val files = registerForActivityResult(StartActivityForResult()) { result ->
        val data = result.data?.takeIf { result.resultCode == RESULT_OK }
        val many = data?.clipData?.let { clip -> List(clip.itemCount) { clip.getItemAt(it).uri } }
        choosing?.onReceiveValue((many ?: listOfNotNull(data?.data)).filter { it.scheme == "content" }.toTypedArray())
        choosing = null
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        window.isNavigationBarContrastEnforced = false
        store = Store(this)
        wake = Wake(this)
        root = FrameLayout(this)
        panel = ScrollView(this).apply { isFillViewport = true }
        root.addView(panel, MATCH_PARENT, MATCH_PARENT)
        setContentView(root)
        // The page gets the space that is left, so it needs to know nothing about bars.
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val taken = insets.getInsets(Type.systemBars() or Type.displayCutout() or Type.ime())
            view.setPadding(taken.left, taken.top, taken.right, taken.bottom)
            WindowInsetsCompat.CONSUMED
        }
        onBackPressedDispatcher.addCallback(this) {
            val page = client
            when {
                panel.visibility == View.VISIBLE && onBack != null -> onBack!!()
                panel.visibility != View.VISIBLE && page != null && page.canGoBack() -> page.goBack()
                else -> moveTaskToBack(true)
            }
        }
        val isOld = savedInstanceState != null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (isOld || !answer(intent)) begin()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        answer(intent)
    }

    override fun onResume() {
        super.onResume()
        if (isLost) client?.again() else if (panel.visibility != View.VISIBLE) returned()
    }

    /** The buttons on the side change the volume of the computer while its page wants them. */
    // Public in Android. Only the class from AndroidX in between marks it as its own.
    @SuppressLint("RestrictedApi")
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val way = when (event.keyCode) {
            KeyEvent.KEYCODE_VOLUME_UP -> 1
            KeyEvent.KEYCODE_VOLUME_DOWN -> -1
            else -> 0
        }
        val page = client?.takeIf { way != 0 && panel.visibility != View.VISIBLE && it.takesKeys() }
            ?: return super.dispatchKeyEvent(event)
        return event.action != KeyEvent.ACTION_DOWN || page.turn(way, event.repeatCount > 0)
    }

    override fun onDestroy() {
        super.onDestroy()
        clock.removeCallbacksAndMessages(null)
        worker.shutdown()
        client?.destroy()
    }

    /** What another app or the icon asked for. */
    private fun answer(intent: Intent): Boolean {
        val text = when (intent.action) {
            CHANGE -> return true.also { if (client == null) begin(); setup() }
            Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)
            Intent.ACTION_VIEW -> intent.dataString
            else -> return false
        }
        if (client == null) begin()
        val invitation = Invitation.parse(text ?: "")
        if (invitation == null) tell(getString(R.string.other_code)) else meet(invitation, isOwn = false)
        return true
    }

    private fun begin() = store.computer?.let { open(it, "") } ?: setup()

    // Connecting

    /** Asks before a computer is replaced, and about every link that came from outside. */
    private fun meet(invitation: Invitation, isOwn: Boolean) {
        val known = store.computer
        if (isOwn && (known == null || known.fingerprint == invitation.fingerprint)) return accept(invitation)
        // Another address is another origin, so the pairing does not outlive that either.
        val isSame = known?.fingerprint == invitation.fingerprint && known.name == invitation.address.toString()
        val question = getString(R.string.connect_to, invitation.address.toString()) +
            if (known != null && !isSame) "\n\n" + getString(R.string.replaces, known.name) else ""
        AlertDialog.Builder(this).setMessage(question)
            .setPositiveButton(R.string.connect) { _, _ -> accept(invitation) }
            .setNegativeButton(R.string.cancel, null)
            .show()
    }

    private fun accept(invitation: Invitation) = find(invitation.address) { ip ->
        become(Computer(ip, invitation.address.port, invitation.address.toString(), invitation.fingerprint), invitation.fragment())
    }

    /** Without a code the certificate is compared by the person. */
    private fun enter(written: String) {
        Invitation.parse(written)?.let { return meet(it, isOwn = true) }
        val address = Address.parse(written) ?: return tell(getString(R.string.no_address))
        find(address) { ip ->
            val now = turn
            worker.execute {
                val seen = try { Pinned.look(ip, address.port) } catch (_: IOException) { null }
                runOnUiThread {
                    if (now != turn) return@runOnUiThread
                    if (seen == null) {
                        address(written)
                        return@runOnUiThread tell(getString(R.string.no_answer, address.toString()))
                    }
                    val back = { address(written) }
                    show(R.string.compare, getString(R.string.compare_how, seen.readable()), back) {
                        button(R.string.matches, isMain = true) { become(Computer(ip, address.port, address.toString(), seen), "") }
                        button(R.string.differs, onPress = back)
                    }
                }
            }
        }
    }

    /**
     * The page is always opened by number. For a name the computer may show a
     * certificate made for browsers, which is not the one in the code.
     */
    private fun find(address: Address, then: (String) -> Unit) {
        val now = ++turn
        show(R.string.connecting, address.toString(), ::begin) {}
        worker.execute {
            val ip = try {
                InetAddress.getAllByName(address.host).firstOrNull { it is Inet4Address }?.hostAddress
            } catch (_: IOException) {
                null
            }
            runOnUiThread {
                if (now != turn) return@runOnUiThread
                if (ip != null) return@runOnUiThread then(ip)
                setup()
                tell(getString(R.string.not_found, address.host))
            }
        }
    }

    private fun become(computer: Computer, fragment: String) {
        val known = store.computer
        if (known?.origin != computer.origin || known.fingerprint != computer.fingerprint) forget()
        store.computer = computer
        open(computer, fragment)
    }

    private fun forget() {
        val page = client ?: Client(this, store.computer ?: return, this)
        page.clearSslPreferences()
        page.clearCache(true)
        drop(page)
        WebStorage.getInstance().deleteAllData()
        store.computer = null
        wake.forget()
        MediaService.stop(this)
        Widget.tell(this, null)
    }

    private fun drop(page: Client?) {
        root.removeView(page)
        page?.destroy()
        client = null
        isLost = false
        stayAwake(false)
    }

    private fun open(computer: Computer, fragment: String) {
        turn++
        drop(client)
        waiting(R.string.connecting, computer.name)
        client = Client(this, computer, this).also {
            it.setBackgroundColor(getColor(R.color.ground))
            root.addView(it, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            it.start(fragment)
        }
    }

    // What the page reports

    override fun appeared() {
        isLost = false
        // Somebody may just be choosing another computer above it.
        if (onBack == null) panel.visibility = View.GONE
        clock.postDelayed(::learn, 3_000)
    }

    override fun unreachable() {
        val name = store.computer?.name ?: return
        // The same screen stays while the app keeps trying, so that its buttons can be pressed.
        if (onBack == null && !isLost) lost(getString(R.string.lost_why, name))
        isLost = true
        clock.removeCallbacksAndMessages(null)
        clock.postDelayed({ if (isLost) client?.again() }, 4_000)
    }

    /** The page stays when the app is left, and the computer may have gone to sleep since. */
    private fun returned() {
        val computer = store.computer ?: return
        val now = turn
        worker.execute {
            // The first try may fail because the network of the phone is only waking up.
            val isThere = (1..3).any { Pinned.answers(computer.ip, computer.port) }
            runOnUiThread {
                if (now != turn || client == null || panel.visibility == View.VISIBLE) return@runOnUiThread
                if (isThere) learn() else unreachable()
            }
        }
    }

    /** Remembers how to wake the computer. The page may still be pairing, then it waits. */
    private fun learn() {
        val computer = store.computer ?: return
        if (isLost || client == null || !lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) return
        worker.execute {
            try {
                wake.learn(computer)
                runOnUiThread(::allowOutside)
            } catch (_: Unpaired) {
                clock.postDelayed(::learn, 10_000)
            } catch (_: IOException) {
                // The next start asks again.
            }
        }
    }

    /** The page is paired, so the widget and the notification can work as well. */
    private fun allowOutside() {
        if (isDestroyed || !lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) return
        Widget.tell(this, null)
        MediaService.start(this)
    }

    private fun lost(text: String) = show(R.string.lost, text, null) {
        val sleeper = store.computer?.let(wake::sleeper)
        if (sleeper != null) button(R.string.wake, isMain = true) { wake(sleeper) }
        button(R.string.change) { setup() }
    }

    private fun wake(sleeper: Sleeper) {
        val now = turn
        worker.execute {
            val text = try {
                wake.send(sleeper)
                R.string.woken
            } catch (_: NotAtHome) {
                R.string.not_home
            } catch (_: IOException) {
                R.string.not_woken
            }
            runOnUiThread { if (now == turn && isLost && onBack == null) lost(getString(text)) }
        }
    }

    override fun forged() {
        val name = store.computer?.name ?: return
        // Closed only after the page was told that the connection is refused.
        clock.post {
            drop(client)
            onBack = null
            show(R.string.forged, getString(R.string.forged_why, name), null) {
                button(R.string.again, isMain = true) { begin() }
                button(R.string.change) { setup() }
            }
        }
    }

    override fun crashed() {
        clock.post { begin() }
    }

    override fun elsewhere() {
        AlertDialog.Builder(this).setMessage(R.string.only_one)
            .setPositiveButton(R.string.change) { _, _ -> setup() }
            .setNegativeButton(R.string.cancel, null)
            .show()
    }

    override fun choose(done: ValueCallback<Array<Uri>>) {
        choosing?.onReceiveValue(null)
        choosing = done
        val any = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        try {
            files.launch(any)
        } catch (_: ActivityNotFoundException) {
            choosing = null
            done.onReceiveValue(null)
        }
    }

    override fun download(url: String, name: String) {
        val fingerprint = store.computer?.fingerprint ?: return
        val resolver = applicationContext.contentResolver
        tell(getString(R.string.saving, name))
        worker.execute {
            val text = try {
                save(resolver, url, name, fingerprint)
                R.string.saved
            } catch (_: Exception) {
                R.string.not_saved
            }
            clock.post { tell(getString(text, name)) }
        }
    }

    override fun stayAwake(wanted: Boolean) =
        if (wanted) window.addFlags(FLAG_KEEP_SCREEN_ON) else window.clearFlags(FLAG_KEEP_SCREEN_ON)

    override fun colour(css: String) {
        val digits = css.trim().removePrefix("#")
        val full = if (digits.length == 3) digits.map { "$it$it" }.joinToString("") else digits
        if (full.matches(Regex("[0-9a-fA-F]{6}"))) paint(Color.parseColor("#$full"))
    }

    // The plain screen

    private fun paint(colour: Int) {
        root.setBackgroundColor(colour)
        WindowCompat.getInsetsController(window, root).apply {
            isAppearanceLightStatusBars = ColorUtils.calculateLuminance(colour) > 0.5
            isAppearanceLightNavigationBars = isAppearanceLightStatusBars
        }
    }

    private fun tell(text: String) = Toast.makeText(applicationContext, text, Toast.LENGTH_LONG).show()

    private fun setup() {
        turn++
        val known = store.computer
        val back = if (known == null) null else ::begin
        show(R.string.welcome, getString(R.string.how), back) {
            button(R.string.scan, isMain = true) { scan.launch(Intent(this@MainActivity, ScanActivity::class.java)) }
            button(R.string.enter) { address("") }
            if (known != null) button(R.string.outside) { startActivity(Intent(this@MainActivity, OutsideActivity::class.java)) }
            if (known != null) button(R.string.forget) {
                AlertDialog.Builder(this@MainActivity).setMessage(getString(R.string.forget_sure, known.name))
                    .setPositiveButton(R.string.forget) { _, _ -> forget(); setup() }
                    .setNegativeButton(R.string.cancel, null)
                    .show()
            }
        }
    }

    private fun address(written: String) = show(R.string.enter, getString(R.string.enter_how), ::setup) {
        val field = EditText(context).apply {
            setText(written)
            hint = "192.168.1.5"
            contentDescription = getString(R.string.enter)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            imeOptions = EditorInfo.IME_ACTION_GO
            setTextColor(getColor(R.color.ink))
            setHintTextColor(getColor(R.color.ink_2))
            setOnEditorActionListener { _, _, _ -> true.also { enter(text.toString()) } }
        }
        addView(field, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(16) })
        button(R.string.connect, isMain = true) { enter(field.text.toString()) }
    }

    /** Says what is going on while there is no page. */
    private fun waiting(title: Int, text: String) = show(title, text, null) {
        button(R.string.change) { setup() }
    }

    private fun show(title: Int, text: String, back: (() -> Unit)?, fill: LinearLayout.() -> Unit) {
        onBack = back
        paint(getColor(R.color.ground))
        val list = Column().apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(24), dp(24), dp(24), dp(24))
        }
        fun line(content: String, size: Float, colour: Int) = TextView(this).apply {
            this.text = content
            textSize = size
            setTextColor(getColor(colour))
            setPadding(0, 0, 0, dp(12))
            list.addView(this, MATCH_PARENT, WRAP_CONTENT)
        }
        if (title == R.string.welcome) list.addView(ImageView(this).apply {
            setImageResource(R.mipmap.icon)
        }, LinearLayout.LayoutParams(dp(72), dp(72)).apply { bottomMargin = dp(20) })
        ViewCompat.setAccessibilityHeading(line(getString(title), 24f, R.color.ink), true)
        line(text, 16f, R.color.ink_2)
        list.fill()
        panel.removeAllViews()
        panel.addView(FrameLayout(this).apply {
            addView(list, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT, Gravity.CENTER_HORIZONTAL))
        }, MATCH_PARENT, WRAP_CONTENT)
        panel.setBackgroundColor(getColor(R.color.ground))
        panel.visibility = View.VISIBLE
    }

    /** Not wider than what can be read, on a tablet or on its side. */
    private inner class Column : LinearLayout(this@MainActivity) {
        override fun onMeasure(width: Int, height: Int) {
            val fitting = minOf(dp(480), MeasureSpec.getSize(width))
            super.onMeasure(MeasureSpec.makeMeasureSpec(fitting, MeasureSpec.EXACTLY), height)
        }
    }

    private fun LinearLayout.button(label: Int, isMain: Boolean = false, onPress: () -> Unit) {
        val button = Button(context).apply {
            setText(label)
            isAllCaps = false
            textSize = 16f
            stateListAnimator = null
            minHeight = dp(52)
            setBackgroundResource(if (isMain) R.drawable.button else R.drawable.button_plain)
            setTextColor(getColor(if (isMain) R.color.on_accent else R.color.ink))
            setOnClickListener { onPress() }
        }
        addView(button, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(12) })
    }

    private fun dp(value: Int) = (value * resources.displayMetrics.density).toInt()

    private companion object {
        const val CHANGE = "io.github.jusbenny0.remoteanything.CHANGE"
    }
}
