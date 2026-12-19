package local.transcribber

import android.content.Context
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.util.TypedValue
import android.view.Gravity
import android.widget.Button
import android.widget.TextView

/** Colours from the desktop app (DESIGN.md): graphite background, orange accent. */
object Palette {
    val background = Color.parseColor("#161518")
    val surface = Color.parseColor("#232227")
    val text = Color.parseColor("#F7F7F8")
    val muted = Color.parseColor("#8A8990")
    val accent = Color.parseColor("#FF6A3D")
    val recording = Color.parseColor("#C42B1C")
}

fun Context.dp(value: Int): Int =
    TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value.toFloat(), resources.displayMetrics)
        .toInt()

fun rounded(color: Int, radius: Float): GradientDrawable =
    GradientDrawable().apply { setColor(color); cornerRadius = radius }

fun Context.label(text: String, size: Float = 15f, color: Int = Palette.text) =
    TextView(this).apply {
        this.text = text
        textSize = size
        setTextColor(color)
    }

fun Context.pill(text: String, color: Int = Palette.surface, onClick: () -> Unit) =
    Button(this).apply {
        this.text = text
        isAllCaps = false
        textSize = 15f
        setTextColor(Palette.text)
        background = rounded(color, dp(22).toFloat())
        gravity = Gravity.CENTER
        setPadding(dp(18), 0, dp(18), 0)
        setOnClickListener { onClick() }
    }
