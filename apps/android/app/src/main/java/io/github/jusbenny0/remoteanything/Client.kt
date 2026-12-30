package io.github.jusbenny0.remoteanything

import android.annotation.SuppressLint
import android.content.Context
import android.net.Uri
import android.graphics.Bitmap
import android.net.http.SslError
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONObject

/** The page of one computer. It reaches this computer and nothing else. */
@SuppressLint("SetJavaScriptEnabled", "ViewConstructor")
class Client(context: Context, private val computer: Computer, private val on: Events) : WebView(context) {
    interface Events {
        fun appeared()
        fun unreachable()
        /** Another certificate than that of the computer. Nothing was sent. */
        fun forged()
        fun crashed()
        fun elsewhere()
        fun choose(done: ValueCallback<Array<Uri>>)
        fun download(url: String, name: String)
        fun stayAwake(wanted: Boolean)
        fun colour(css: String)
        /** Where else the computer can be reached, as it says itself. */
        fun learned(addresses: List<Address>)
    }

    private var hasFailed = false
    /** The page while it wants the volume buttons. Otherwise they belong to the phone. */
    private var keys: JavaScriptReplyProxy? = null

    init {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        // The layout of the client is made for the size it asks for.
        settings.textZoom = 100
        overScrollMode = OVER_SCROLL_NEVER
        webViewClient = Guard()
        webChromeClient = object : WebChromeClient() {
            override fun onShowFileChooser(view: WebView, done: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
                on.choose(done)
                return true
            }
        }
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER) &&
            WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)
        ) {
            val origin = setOf(computer.origin)
            WebViewCompat.addWebMessageListener(this, "remoteAnythingApp", origin) { _, message, _, isMain, reply ->
                if (isMain) hear(JSONObject(message.data ?: "{}"), reply)
            }
            WebViewCompat.addDocumentStartJavaScript(this, SCRIPT, origin)
        }
    }

    @SuppressLint("RequiresFeature")
    private fun hear(message: JSONObject, reply: JavaScriptReplyProxy) {
        when (message.optString("type")) {
            "download" -> message.getString("url").let { if (computer.owns(it)) on.download(it, message.optString("name")) }
            "awake" -> on.stayAwake(message.getBoolean("wanted"))
            "volume-keys" -> keys = reply.takeIf { message.getBoolean("wanted") }
            "addresses" -> message.getJSONArray("list").let { list ->
                on.learned(List(minOf(list.length(), 16)) { list.optString(it) }.mapNotNull(Address::parse))
            }
            "colour" -> on.colour(message.getString("css"))
        }
    }

    fun start(fragment: String) = loadUrl("${computer.origin}/$fragment")

    /** Whether the page takes a volume button, [way] is 1 for louder and -1 for quieter. */
    @SuppressLint("RequiresFeature")
    fun turn(way: Int, isHeld: Boolean): Boolean {
        val page = keys ?: return false
        page.postMessage(JSONObject().put("type", "volume-key").put("way", way).put("held", isHeld).toString())
        return true
    }

    fun takesKeys() = keys != null

    fun again() {
        hasFailed = false
        reload()
    }

    private inner class Guard : WebViewClient() {
        /**
         * Asked for every connection, also a WebSocket, because res/xml/network.xml
         * trusts no authority.
         */
        @SuppressLint("WebViewClientOnReceivedSslError")
        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
            val shown = error.certificate.x509Certificate?.encoded
            if (shown != null && computer.fingerprint.fits(shown)) return handler.proceed()
            handler.cancel()
            hasFailed = true
            on.forged()
        }

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (computer.owns(request.url.toString())) return false
            on.elsewhere()
            return true
        }

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
            if (request.url.scheme in LOCAL || computer.owns(request.url.toString())) null
            else WebResourceResponse("text/plain", "utf-8", 403, "Refused", emptyMap(), "".byteInputStream())

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame || hasFailed) return
            hasFailed = true
            on.unreachable()
        }

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            keys = null
        }

        override fun onPageCommitVisible(view: WebView, url: String) {
            if (!hasFailed) on.appeared()
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            on.crashed()
            return true
        }
    }

    private companion object {
        val LOCAL = setOf("blob", "data")

        /**
         * What a browser does for the page and a WebView does not: saving files,
         * whose addresses work only once, keeping the screen on, and giving the
         * bars of the phone the colour of the page.
         */
        val SCRIPT = """
            (() => {
              Object.defineProperty(window, "remoteAnythingAppHas", { value: ["volume-keys"] });
              const tell = (message) => remoteAnythingApp.postMessage(JSON.stringify(message));
              const click = HTMLAnchorElement.prototype.click;
              HTMLAnchorElement.prototype.click = function () {
                if (!this.hasAttribute("download")) return click.call(this);
                tell({ type: "download", url: this.href, name: this.download });
              };
              const request = async () => {
                tell({ type: "awake", wanted: true });
                return Object.assign(new EventTarget(), {
                  type: "screen",
                  released: false,
                  async release() {
                    if (this.released) return;
                    this.released = true;
                    tell({ type: "awake", wanted: false });
                  },
                });
              };
              Object.defineProperty(navigator, "wakeLock", { configurable: true, value: { request } });
              addEventListener("DOMContentLoaded", () => {
                const theme = document.querySelector('meta[name="theme-color"]');
                if (!theme) return;
                const show = () => tell({ type: "colour", css: theme.content });
                new MutationObserver(show).observe(theme, { attributes: true });
                show();
              });
            })();
        """.trimIndent()
    }
}
