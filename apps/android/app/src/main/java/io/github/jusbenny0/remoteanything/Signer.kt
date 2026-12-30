package io.github.jusbenny0.remoteanything

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.IOException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import org.json.JSONObject

/** The page has no key: nobody has paired, or the key was not to be stored. */
class Unpaired : IOException("this phone is not paired")

/** The WebView is too old to guard a key, so the page keeps it in a form that is not used here. */
class Unguarded : IOException("the key is not guarded by the WebView")

/**
 * Signs with the key of the phone while its page is closed.
 *
 * The key belongs to the page and the WebView does not let anybody read it. So
 * it stays there: a page of the app with the same origin, for which nothing is
 * loaded from the network, lets the WebView sign and tells only the signature.
 */
class Signer(private val context: Context, computer: Computer) {
    private val origin = computer.origin
    private val main = Handler(Looper.getMainLooper())

    /** Signs what [message] makes of the public key. Waits, so not for the main thread. */
    fun sign(message: (publicKey: ByteArray) -> ByteArray): ByteArray {
        val signature = CompletableFuture<ByteArray>()
        var page: WebView? = null
        main.post {
            try {
                page = open(message, signature)
            } catch (error: RuntimeException) {
                // For example while the WebView is being updated.
                signature.completeExceptionally(IOException("no WebView", error))
            }
        }
        try {
            return signature.get(PATIENCE, TimeUnit.SECONDS)
        } catch (error: ExecutionException) {
            throw error.cause as? IOException ?: IOException(error.cause)
        } catch (error: TimeoutException) {
            throw IOException("the WebView did not sign", error)
        } finally {
            main.post { page?.destroy() }
        }
    }

    @SuppressLint("SetJavaScriptEnabled", "RequiresFeature")
    private fun open(message: (ByteArray) -> ByteArray, signature: CompletableFuture<ByteArray>): WebView {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) throw IllegalStateException("old WebView")
        val page = WebView(context.applicationContext)
        page.settings.javaScriptEnabled = true
        page.settings.domStorageEnabled = true
        page.settings.blockNetworkLoads = true
        page.settings.allowFileAccess = false
        page.settings.allowContentAccess = false
        page.webViewClient = object : WebViewClient() {
            /** Nothing comes from the computer, which may be off or somebody else. */
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest) =
                if (request.isForMainFrame && request.url.toString() == "$origin$PATH") {
                    WebResourceResponse("text/html", "utf-8", 200, "OK", mapOf("Cache-Control" to "no-store"), PAGE.byteInputStream())
                } else {
                    WebResourceResponse("text/plain", "utf-8", 403, "Refused", emptyMap(), "".byteInputStream())
                }

            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                signature.completeExceptionally(IOException("the WebView has ended"))
                return true
            }
        }
        WebViewCompat.addWebMessageListener(page, "remoteAnythingSigner", setOf(origin)) { _, said, _, isMain, reply ->
            if (isMain) hear(JSONObject(said.data ?: "{}"), reply, message, signature)
        }
        page.loadUrl("$origin$PATH")
        return page
    }

    @SuppressLint("RequiresFeature")
    private fun hear(
        said: JSONObject,
        reply: JavaScriptReplyProxy,
        message: (ByteArray) -> ByteArray,
        signature: CompletableFuture<ByteArray>,
    ) {
        try {
            when {
                said.has("key") -> reply.postMessage(Handshake.encode(message(Handshake.decode(said.getString("key")))))
                said.has("signature") -> signature.complete(Handshake.decode(said.getString("signature")))
                said.optString("problem") == "unpaired" -> signature.completeExceptionally(Unpaired())
                said.optString("problem") == "unguarded" -> signature.completeExceptionally(Unguarded())
                else -> signature.completeExceptionally(IOException(said.optString("problem")))
            }
        } catch (error: RuntimeException) {
            signature.completeExceptionally(IOException(error))
        }
    }

    private companion object {
        const val PATIENCE = 20L
        const val PATH = "/app/sign"

        /** Reads what `apps/web/src/link/store.ts` has stored, and changes nothing. */
        val PAGE = """
            <!doctype html><meta charset="utf-8"><script>
            const tell = (message) => remoteAnythingSigner.postMessage(JSON.stringify(message));
            const encode = (bytes) =>
              btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
            const decode = (text) =>
              Uint8Array.from(atob(text.replaceAll("-", "+").replaceAll("_", "/")), (c) => c.charCodeAt(0));
            const load = () => new Promise((resolve, reject) => {
              const opening = indexedDB.open("remoteanything");
              let isNew = false;
              // There is none yet, and making it is up to the client.
              opening.onupgradeneeded = () => { isNew = true; opening.transaction.abort(); };
              opening.onerror = () => (isNew ? resolve(undefined) : reject(opening.error));
              opening.onsuccess = () => {
                const database = opening.result;
                if (!database.objectStoreNames.contains("computer")) return void (database.close(), resolve(undefined));
                const reading = database.transaction("computer").objectStore("computer").get(0);
                reading.onsuccess = () => (database.close(), resolve(reading.result));
                reading.onerror = () => (database.close(), reject(reading.error));
              };
            });
            (async () => {
              const saved = await load();
              if (!saved) return tell({ problem: "unpaired" });
              if (!(saved.privateKey instanceof CryptoKey)) return tell({ problem: "unguarded" });
              remoteAnythingSigner.onmessage = async ({ data }) => {
                try {
                  const signature = await crypto.subtle.sign("Ed25519", saved.privateKey, decode(data));
                  tell({ signature: encode(new Uint8Array(signature)) });
                } catch (error) {
                  tell({ problem: String(error) });
                }
              };
              tell({ key: encode(saved.publicKey) });
            })().catch((error) => tell({ problem: String(error) }));
            </script>
        """.trimIndent()
    }
}
