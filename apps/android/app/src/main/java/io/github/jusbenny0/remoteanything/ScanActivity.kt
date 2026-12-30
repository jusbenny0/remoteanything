package io.github.jusbenny0.remoteanything

import android.Manifest.permission.CAMERA
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.graphics.Color
import android.os.Bundle
import android.util.Size
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.TextView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.NotFoundException
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors

/** Looks for the code of `ractl pair` and returns its text as [LINK]. */
class ScanActivity : ComponentActivity() {
    private val worker = Executors.newSingleThreadExecutor()
    private lateinit var preview: PreviewView
    private lateinit var hint: TextView

    private val ask = registerForActivityResult(RequestPermission()) { granted ->
        if (granted) return@registerForActivityResult watch()
        Toast.makeText(this, R.string.no_camera, Toast.LENGTH_LONG).show()
        finish()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
        super.onCreate(savedInstanceState)
        preview = PreviewView(this)
        hint = TextView(this).apply {
            setText(R.string.scan_hint)
            setTextColor(Color.WHITE)
            setBackgroundColor(0x99000000.toInt())
            textSize = 16f
            gravity = Gravity.CENTER
        }
        val space = (16 * resources.displayMetrics.density).toInt()
        ViewCompat.setOnApplyWindowInsetsListener(hint) { view, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            view.setPadding(space + bars.left, space, space + bars.right, space + bars.bottom)
            insets
        }
        setContentView(FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            addView(preview, MATCH_PARENT, MATCH_PARENT)
            addView(hint, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
        })
        if (checkSelfPermission(CAMERA) == PERMISSION_GRANTED) watch()
        else if (savedInstanceState == null) ask.launch(CAMERA)
    }

    override fun onDestroy() {
        super.onDestroy()
        worker.shutdown()
    }

    private fun watch() {
        val controller = LifecycleCameraController(this)
        controller.setEnabledUseCases(LifecycleCameraController.IMAGE_ANALYSIS)
        controller.imageAnalysisResolutionSelector = ResolutionSelector.Builder()
            .setResolutionStrategy(ResolutionStrategy(Size(1280, 720), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER))
            .build()
        controller.setImageAnalysisAnalyzer(worker, ImageAnalysis.Analyzer(::look))
        controller.bindToLifecycle(this)
        preview.controller = controller
    }

    private val reader = MultiFormatReader().apply {
        // Terminals often show the code light on dark.
        setHints(
            mapOf(
                DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
                DecodeHintType.TRY_HARDER to true,
                DecodeHintType.ALSO_INVERTED to true,
            ),
        )
    }

    private fun look(image: ImageProxy) {
        val text = image.use {
            val plane = it.planes[0]
            val light = ByteArray(plane.buffer.remaining()).also(plane.buffer::get)
            // The last row may come without what fills it up.
            val rows = minOf(it.height, (light.size + plane.rowStride - it.width) / plane.rowStride)
            val source = PlanarYUVLuminanceSource(light.copyOf(plane.rowStride * it.height), plane.rowStride, it.height, 0, 0, it.width, rows, false)
            try {
                reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))).text
            } catch (_: NotFoundException) {
                null
            } finally {
                reader.reset()
            }
        } ?: return
        runOnUiThread {
            if (isFinishing) return@runOnUiThread
            if (Invitation.parse(text) == null) return@runOnUiThread hint.setText(R.string.other_code)
            setResult(RESULT_OK, Intent().putExtra(LINK, text))
            finish()
        }
    }

    companion object {
        const val LINK = "link"
    }
}
