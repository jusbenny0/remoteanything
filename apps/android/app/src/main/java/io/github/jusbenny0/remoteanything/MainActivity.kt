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
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import java.io.IOException
import java.net.Inet4Address
import java.net.InetAddress
import java.net.URL
import java.util.concurrent.Executors

/** Either the page of the computer, or one plain screen above it. */
class MainActivity : ComponentActivity(), Client.Events, Tunnel.Events {
    private val worker = Executors.newCachedThreadPool()
    private val clock = Handler(Looper.getMainLooper())
    private lateinit var store: Store
    private lateinit var wake: Wake
    private lateinit var root: FrameLayout
    private lateinit var panel: ScrollView
    private var client: Client? = null
    private lateinit var tunnel: Tunnel
    private lateinit var networks: Networks
    private lateinit var finder: Finder
    /** The page could not be loaded and has to be asked for again. */
    private var isLost = false
    /** Android took the page away, mostly to get memory. */
    private var isCrashed = false
    /** The computer answers nowhere. The page may still be there below. */
    private var isAway = false
    private var isForged = false
    /** The same about an address that is tried for pairing. */
    private var wasForged = false
    private val retry = Retry(clock::postDelayed, clock::removeCallbacks, ::attempt)
    /** Marks the next question how to wake the computer in [clock]. */
    private val asking = Any()
    /** Until that question, longer each time while nobody pairs. */
    private var pause = ASKING
    /** What came of waking the computer, for the screen that says it does not answer. */
    private var note: Int? = null
    /** The text of that screen while it is there. */
    private var shown: String? = null
    /** What the app was opened for has been answered before. */
    private var isOld = false
    /** The page can go through the tunnel. Nothing is answered before that. */
    private var isReady = false
    private var pageColour: Int? = null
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
        tunnel = Tunnel(this)
        networks = Networks(this) { tunnel.refresh() }
        finder = Finder(this, ::discovered)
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
        isOld = savedInstanceState != null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        // Everything of the page goes through the tunnel, and nothing around it.
        val way = ProxyConfig.Builder().addProxyRule("http://127.0.0.1:${tunnel.port}").removeImplicitRules().build()
        ProxyController.getInstance().setProxyOverride(way, mainExecutor) {
            isReady = true
            if (!isDestroyed && (isOld || !answer(intent))) begin()
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        isOld = false
        if (isReady) answer(intent)
    }

    override fun onStart() {
        super.onStart()
        networks.start()
        if (isAway) seek()
        retry.shown()
    }

    override fun onStop() {
        super.onStop()
        networks.stop()
        retry.hidden()
        clock.removeCallbacksAndMessages(asking)
        finder.stop()
    }

    override fun onResume() {
        super.onResume()
        if (!isLost && client != null) soon()
    }

    /** Does nothing if all is well. */
    private fun attempt() {
        when {
            isCrashed -> begin()
            isLost -> client?.again()
            isAway -> tunnel.refresh()
        }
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
        tunnel.close()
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

    /** From the plain screen to the page, if that is still there. */
    private fun back() {
        turn++
        onBack = null
        tunnel.computer = store.computer
        if (client != null && !isLost && !isAway) reveal() else begin()
    }

    // Connecting

    /** Asks before a computer is replaced, and about every link that came from outside. */
    private fun meet(invitation: Invitation, isOwn: Boolean) {
        val known = store.computer
        val isOther = known != null && known.fingerprint != invitation.fingerprint
        val accept = { pair(invitation.fingerprint, invitation.address, invitation.fragment()) }
        if (isOwn && !isOther) return accept()
        // An address more is no loss, but the one an older agent was paired at is.
        val isReplaced = isOther || known?.isFixed == true
        val question = getString(R.string.connect_to, invitation.address.toString()) +
            if (isReplaced) "\n\n" + getString(R.string.replaces, known?.name) else ""
        AlertDialog.Builder(this).setMessage(question)
            .setPositiveButton(R.string.connect) { _, _ -> accept() }
            .setNegativeButton(R.string.cancel, null)
            .show()
    }

    /** Without a code the certificate is compared by the person. */
    private fun enter(written: String) {
        Invitation.parse(written)?.let { return meet(it, isOwn = true) }
        val address = Address.parse(written) ?: return tell(getString(R.string.no_address))
        val now = ++turn
        show(R.string.connecting, address.toString(), ::back) {}
        worker.execute {
            val seen = try {
                InetAddress.getAllByName(address.host).firstNotNullOfOrNull { ip ->
                    try { Pinned.look(ip, address.port) } catch (_: IOException) { null }
                }
            } catch (_: IOException) {
                null
            }
            runOnUiThread {
                if (now != turn) return@runOnUiThread
                val back = { address(written) }
                if (seen == null) return@runOnUiThread back().also { tell(getString(R.string.no_answer, address.toString())) }
                show(R.string.compare, getString(R.string.compare_how, seen.readable()), back) {
                    button(R.string.matches, isMain = true) { pair(seen, address, "") }
                    button(R.string.differs, onPress = back)
                }
            }
        }
    }

    /**
     * Opens the page by the name that is right at every address, if the agent
     * knows it, else by the address where it answers.
     */
    private fun pair(fingerprint: Fingerprint, address: Address, fragment: String) {
        val now = ++turn
        show(R.string.connecting, address.toString(), ::back) {}
        val known = store.computer
        val authority = Computer.authorityOf(fingerprint)
        val computer = known?.takeIf { it.fingerprint == fingerprint && !it.isFixed }?.run { copy(places = learned(listOf(address)).places, removed = removed - address) }
            ?: Computer(fingerprint, authority, listOf(Place(address)))
        // The other addresses may not help out here.
        wasForged = false
        tunnel.computer = Computer(fingerprint, authority, listOf(Place(address)))
        worker.execute {
            val answer = try {
                val page = Pinned.open(URL(computer.origin + "/"), fingerprint, tunnel.proxy)
                try { page.responseCode } finally { page.disconnect() }
            } catch (_: IOException) {
                null
            }
            val ip = if (answer == 403) try { InetAddress.getAllByName(address.host).firstOrNull { it is Inet4Address }?.hostAddress } catch (_: IOException) { null } else null
            runOnUiThread {
                if (now != turn) return@runOnUiThread
                when {
                    answer == 200 -> become(computer, fragment)
                    // An older agent.
                    ip != null -> Address(ip, address.port).let { become(Computer(fingerprint, it.toString(), listOf(Place(it))), fragment) }
                    else -> {
                        setup()
                        tell(if (wasForged) getString(R.string.forged) else getString(R.string.no_answer, address.toString()))
                    }
                }
            }
        }
    }

    private fun become(computer: Computer, fragment: String) {
        val known = store.computer
        if (known?.origin != computer.origin || known.fingerprint != computer.fingerprint) forget()
        remember(computer)
        open(computer, fragment)
    }

    private fun remember(computer: Computer) {
        if (store.computer != computer) store.computer = computer
        tunnel.computer = computer
    }

    private fun forget() {
        val page = client ?: Client(this, store.computer ?: return, this)
        page.clearSslPreferences()
        page.clearCache(true)
        drop(page)
        WebStorage.getInstance().deleteAllData()
        store.computer = null
        wake.forget()
        Seen(this).forget()
        MediaService.stop(this)
        Widgets.tell(this)
        tunnel.computer = null
        settle()
    }

    private fun drop(page: Client?) {
        root.removeView(page)
        page?.destroy()
        client = null
        isLost = false
        isCrashed = false
        stayAwake(false)
    }

    private fun open(computer: Computer, fragment: String) {
        turn++
        drop(client)
        tunnel.computer = computer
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
        note = null
        // Somebody may just be looking at the addresses above it.
        reveal()
        soon()
    }

    override fun unreachable() {
        isLost = true
        tunnel.failed()
        showLost()
        retry.later()
    }

    override fun learned(addresses: List<Address>) {
        // An older agent answers only by the address the page was opened from.
        store.computer?.takeIf { !it.isFixed }?.let { remember(it.learned(addresses)) }
    }

    /** Kept only if the computer really answers there. */
    private fun discovered(address: Address) {
        val fingerprint = store.computer?.fingerprint ?: return
        tunnel.prove(address, fingerprint) {
            runOnUiThread {
                val computer = store.computer?.takeIf { !isDestroyed && it.fingerprint == fingerprint && !it.isFixed } ?: return@runOnUiThread
                remember(computer.found(address))
                if (retry.isSeen) tunnel.refresh()
            }
        }
    }

    // What the tunnel reports, from its own threads

    override fun found(address: Address) = runOnUiThread {
        if (isDestroyed || tunnel.computer?.fingerprint != store.computer?.fingerprint) return@runOnUiThread
        settle()
        if (isLost) retry.now() else reveal()
    }

    override fun lost(isForged: Boolean) = runOnUiThread {
        wasForged = isForged
        if (isDestroyed || store.computer == null || tunnel.computer != store.computer) return@runOnUiThread
        isAway = true
        this.isForged = isForged
        // The page tries again by itself, but not at once.
        retry.later()
        if (retry.isSeen) seek()
        showLost()
    }

    private fun seek() = store.computer?.takeIf { !it.isFixed }?.let { finder.start(it.fingerprint) }

    /** The computer is there again, or another one is wanted. */
    private fun settle() {
        isAway = false
        isForged = false
        note = null
        finder.stop()
    }

    private fun reveal() {
        if (onBack != null || client == null) return
        panel.visibility = View.GONE
        pageColour?.let(::paint)
    }

    /** One sentence about what is most likely wrong. */
    private fun showLost() {
        val computer = store.computer ?: return
        if (onBack != null) return
        val addresses = computer.places.map { it.address }
        val needsTailscale = addresses.any { it.isTailscale } && !Whereabouts.hasTailscale() && !Whereabouts.isNear(addresses)
        if (needsTailscale) return show(R.string.tailscale_off, getString(R.string.tailscale_off_why), null) {
            button(R.string.tailscale_open, isMain = true, onPress = ::openTailscale)
            button(R.string.change) { setup() }
        }
        if (isForged) return showForged(computer.name)
        // Its address may have changed, and only a new pairing can find it then.
        if (computer.isFixed) return show(R.string.lost, getString(R.string.lost_fixed, computer.name), null) {
            button(R.string.scan, isMain = true, onPress = ::scan)
            button(R.string.change) { setup() }
        }
        lost(note?.let(::getString) ?: getString(R.string.lost_why, computer.name))
    }

    private fun openTailscale() {
        val app = packageManager.getLaunchIntentForPackage(TAILSCALE)
            ?: Intent(Intent.ACTION_VIEW, Uri.parse("https://play.google.com/store/apps/details?id=$TAILSCALE"))
        try {
            startActivity(app)
        } catch (_: ActivityNotFoundException) {
            tell(getString(R.string.tailscale_missing))
        }
    }

    private fun showForged(name: String) = show(R.string.forged, getString(R.string.forged_why, name), null) {
        button(R.string.again, isMain = true) { begin() }
        button(R.string.change) { setup() }
    }

    /** Not at once, the page comes first. */
    private fun soon() {
        clock.removeCallbacksAndMessages(asking)
        pause = ASKING
        clock.postDelayed(::learn, asking, 3_000)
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
                clock.post {
                    clock.removeCallbacksAndMessages(asking)
                    clock.postDelayed(::learn, asking, pause)
                    pause *= 2
                }
            } catch (error: IOException) {
                // The next start asks again. The page may work even so, and nobody would know why the widget does not.
                Outside.explain(error).takeIf(Seen::isLasting)?.let { problem ->
                    Seen(applicationContext).problem = problem
                    runOnUiThread { Widgets.tell(this) }
                }
            }
        }
    }

    /** The page is paired, so the widget and the notification can work as well. */
    private fun allowOutside() {
        if (isDestroyed || !lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) return
        Widgets.look(this)
        MediaService.start(this)
    }

    /** The same screen stays while the app keeps trying, so that its buttons can be pressed. */
    private fun lost(text: String) {
        if (shown == text && panel.visibility == View.VISIBLE) return
        show(R.string.lost, text, null) { buttons() }
        shown = text
    }

    private fun LinearLayout.buttons() {
        val sleeper = store.computer?.let(wake::sleeper)
        if (sleeper != null) button(R.string.wake, isMain = true) { wake(sleeper) }
        button(R.string.change) { setup() }
    }

    private fun wake(sleeper: Sleeper) {
        val now = turn
        worker.execute {
            val said = try {
                wake.send(sleeper)
                R.string.woken
            } catch (_: NotAtHome) {
                R.string.not_home
            } catch (_: IOException) {
                R.string.not_woken
            }
            runOnUiThread {
                if (now != turn || !isLost && !isAway) return@runOnUiThread
                note = said
                showLost()
            }
        }
    }

    override fun forged() {
        val name = store.computer?.name ?: return
        tunnel.failed()
        // Closed only after the page was told that the connection is refused.
        clock.post {
            drop(client)
            onBack = null
            showForged(name)
        }
    }

    override fun crashed() {
        clock.post {
            drop(client)
            isCrashed = true
            retry.now()
        }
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
        val way = tunnel.proxy
        val resolver = applicationContext.contentResolver
        tell(getString(R.string.saving, name))
        worker.execute {
            val text = try {
                save(resolver, url, name, fingerprint, way)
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
        if (!full.matches(Regex("[0-9a-fA-F]{6}"))) return
        pageColour = Color.parseColor("#$full")
        if (panel.visibility != View.VISIBLE) paint(pageColour!!)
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

    /** Pairing, or once there is a computer, all about the connection to it. */
    private fun setup() {
        turn++
        val computer = store.computer ?: return show(R.string.welcome, getString(R.string.how), null) {
            button(R.string.scan, isMain = true, onPress = ::scan)
            button(R.string.enter) { address("") }
        }
        tunnel.computer = computer
        val current = tunnel.current
        val text = when {
            computer.isFixed -> getString(R.string.fixed_why)
            current == null -> getString(R.string.not_connected)
            else -> getString(R.string.places_why)
        }
        show(R.string.change, text, ::back) {
            for ((address) in computer.places) row(
                address.toString(),
                listOfNotNull(
                    if (address.isTailscale) "Tailscale" else getString(R.string.local),
                    if (address == current) getString(R.string.in_use) else null,
                ).joinToString(" · "),
                // Without any address there would be nothing left to connect to.
                if (computer.places.size > 1) ({ remember(computer.without(address)); setup() }) else null,
            )
            if (!computer.isFixed) button(R.string.add) { add("") }
            button(R.string.scan, onPress = ::scan)
            button(R.string.outside) { startActivity(Intent(this@MainActivity, OutsideActivity::class.java)) }
            button(R.string.forget) {
                AlertDialog.Builder(this@MainActivity).setMessage(getString(R.string.forget_sure, computer.name))
                    .setPositiveButton(R.string.forget) { _, _ -> forget(); setup() }
                    .setNegativeButton(R.string.cancel, null)
                    .show()
            }
        }
    }

    private fun scan() = scan.launch(Intent(this, ScanActivity::class.java))

    /** Another address of the same computer. The certificate tells whether it is. */
    private fun add(written: String) = form(R.string.add, R.string.add_how, R.string.save, written) { text ->
        val address = Address.parse(text) ?: return@form tell(getString(R.string.no_address))
        store.computer?.let { remember(it.added(address)) }
        setup()
    }

    private fun address(written: String) = form(R.string.enter, R.string.enter_how, R.string.connect, written, ::enter)

    private fun form(title: Int, how: Int, done: Int, written: String, use: (String) -> Unit) = show(title, getString(how), ::setup) {
        val field = EditText(context).apply {
            setText(written)
            hint = "192.168.1.5"
            contentDescription = getString(title)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            imeOptions = EditorInfo.IME_ACTION_GO
            setTextColor(getColor(R.color.ink))
            setHintTextColor(getColor(R.color.ink_2))
            setOnEditorActionListener { _, _, _ -> true.also { use(text.toString()) } }
        }
        addView(field, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(16) })
        button(done, isMain = true) { use(field.text.toString()) }
    }

    /** Says what is going on while there is no page. */
    private fun waiting(title: Int, text: String) = show(title, text, null) {
        button(R.string.change) { setup() }
    }

    private fun show(title: Int, text: String, back: (() -> Unit)?, fill: LinearLayout.() -> Unit) {
        onBack = back
        shown = null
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

    private fun LinearLayout.row(title: String, note: String, remove: (() -> Unit)?) {
        val line = LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(64)
            setPadding(dp(16), dp(8), dp(4), dp(8))
            setBackgroundResource(R.drawable.button_plain)
        }
        fun TextView.say(content: String, size: Float, colour: Int) = apply {
            text = content
            textSize = size
            setTextColor(getColor(colour))
        }
        line.addView(LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            addView(TextView(context).say(title, 16f, R.color.ink))
            addView(TextView(context).say(note, 14f, R.color.ink_2))
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        if (remove != null) line.addView(TextView(context).say(getString(R.string.remove), 14f, R.color.accent).apply {
            gravity = Gravity.CENTER
            minHeight = dp(48)
            setPadding(dp(12), 0, dp(12), 0)
            contentDescription = getString(R.string.remove_this, title)
            setOnClickListener { remove() }
        })
        addView(line, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(8) })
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
        const val TAILSCALE = "com.tailscale.ipn"
        const val ASKING = 10_000L
        const val CHANGE = "io.github.jusbenny0.remoteanything.CHANGE"
    }
}
