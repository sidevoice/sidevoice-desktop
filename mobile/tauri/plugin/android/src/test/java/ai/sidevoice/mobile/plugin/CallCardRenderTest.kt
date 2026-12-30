package ai.sidevoice.mobile.plugin

import android.app.Notification
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Rect
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.RemoteViews
import android.widget.TextView
import androidx.core.app.NotificationCompat
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.io.FileOutputStream

/**
 * The call card drawn to PNG, every state, light and dark, mic on and off, plus the long texts: the notification as Android
 * itself lays it out (the platform's DecoratedCustomViewStyle template around [CallCardViews]' views), expanded, collapsed
 * and the public version. Robolectric's native graphics draw the real views (layouts, DM Sans, the bitmaps of
 * [CallCardArt]); what they cannot show is the device's own notification shade (its blur, its exact Material You colours).
 *
 * The PNGs go to `build/call-card-renders` (`cargo xtask mobile test android` copies them to `dist/android-call-card`, CI
 * uploads them): the evidence to compare with the design's renders (research/live-activity-design-2026-11-02/png). The
 * test fails only if a view cannot be drawn.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "es-w412dp-h915dp-xxhdpi")
class CallCardRenderTest {
    private val out = File(System.getProperty("user.dir"), "build/call-card-renders").apply { mkdirs() }
    private val stills = mapOf(
        "straw-hat" to load("straw-hat"),
        "bunny-headphones" to load("bunny-headphones"),
        "wizard-hat" to load("wizard-hat"),
    )

    @Test
    fun everyStateLightAndDark() {
        // The header's name: the app's on a device, the test package's here.
        ApplicationProvider.getApplicationContext<Context>().applicationInfo.nonLocalizedLabel = "Sidevoice"
        for (night in listOf(false, true)) {
            RuntimeEnvironment.setQualifiers(if (night) "+night" else "+notnight")
            for (phase in PHASES) {
                for (muted in listOf(false, true)) {
                    val card = card(phase, muted)
                    val name = "${phase.wire}-${if (muted) "mic-off" else "mic-on"}-${if (night) "dark" else "light"}"
                    render(card, name, headphones = true)
                }
            }
            val appearance = if (night) "dark" else "light"
            // The long texts (the gallery's "long texts"): title and model · machine end in an ellipsis.
            render(
                card(CallCard.Phase.SPEAKING, false).copy(
                    title = "Refactorizar las notificaciones del servicio de llamadas en Android",
                    model = "claude-opus-5-5 · xhigh",
                    machine = "MacBook-Pro-de-Ruben.local",
                ),
                "long-speaking-$appearance",
                headphones = true,
            )
            // The state line's action in English, muted.
            for (phase in listOf(CallCard.Phase.SPEAKING, CallCard.Phase.LISTENING)) {
                val card = card(phase, true)
                val state = if (phase == CallCard.Phase.SPEAKING) "Speaking" else "Listening"
                render(
                    card.copy(words = card.words.copy(state = state, mute = "Mute", unmute = "Unmute", skip = "Skip", cancelSend = "Cancel sending")),
                    "${phase.wire}-en-mic-off-$appearance",
                    headphones = true,
                )
            }
            // No headphones: no audio switch.
            render(card(CallCard.Phase.IDLE, false), "idle-no-headphones-$appearance", headphones = false)
            save(publicVersion(), "public-$appearance", collapsed = true)
        }
        assertTrue(out.listFiles()!!.isNotEmpty())
    }

    /**
     * The state's word in every language of the app (the page's words: sidevoice-web, i18n/locales), with headphones and without, on
     * the design's phone and on the narrowest common one: whole, or not there (the icon alone), never cut.
     */
    @Test
    fun stateWordsAreNeverCut() {
        for ((screen, width) in listOf("+w412dp" to 380, "+w360dp" to 328)) {
            RuntimeEnvironment.setQualifiers(screen)
            for ((language, words) in LANGUAGES) for ((phase, word) in NAMED.zip(words)) for (headphones in listOf(true, false)) {
                assertTrue(phase.named)
                val card = card(phase, false).let { it.copy(words = it.words.copy(state = word, skip = words.last())) }
                val name = "word-${phase.wire}-$language-$width-${if (headphones) "headphones" else "no-headphones"}"
                for ((view, id) in render(card, null, headphones, width).zip(listOf(R.id.call_card_state, R.id.call_card_line_state))) {
                    val text = view.findViewById<TextView>(id)
                    if (text.visibility == View.VISIBLE) assertEquals("$name: cut", 0, text.layout.getEllipsisCount(0))
                    if (id == R.id.call_card_state && width == 380 && !headphones) {
                        assertEquals("$name: the word is missing", View.VISIBLE, text.visibility)
                    }
                }
            }
        }
        // A title short enough leaves the collapsed card room for the word.
        RuntimeEnvironment.setQualifiers("+w412dp")
        val short = render(card(CallCard.Phase.SPEAKING, false).copy(title = "Landing"), "short-title", headphones = true)
        assertEquals(View.VISIBLE, short[1].findViewById<View>(R.id.call_card_line_state).visibility)
    }

    /** The person's pill: the same place in the middle of the notification in its three states, in a card of one height, and a × that
     *  answers to 48 dp, all of them reachable and none of them mute's. */
    @Test
    fun thePillIsInTheMiddle() {
        for ((screen, width) in listOf("+w412dp" to 380, "+w360dp" to 328)) {
            RuntimeEnvironment.setQualifiers(screen)
            val density = ApplicationProvider.getApplicationContext<Context>().resources.displayMetrics.density
            val heights = CallCard.Phase.values().map { render(card(it, false), null, headphones = true, width)[0].height }.toSet()
            assertEquals("the card changes height", 1, heights.size)
            for (phase in listOf(CallCard.Phase.LISTENING, CallCard.Phase.TRANSCRIBING, CallCard.Phase.SAID)) {
                val view = render(card(phase, false), null, headphones = true, width)[0]
                val pill = view.bounds(R.id.call_card_pill)
                assertEquals("${phase.wire}: off the middle", width / 2f, pill.exactCenterX() / density, 0.5f)
                if (phase == CallCard.Phase.SAID) continue
                val cancel = view.bounds(R.id.call_card_cancel)
                assertEquals(48f, cancel.width() / density, 0.5f)
                assertEquals(48f, cancel.height() / density, 0.5f)
                assertTrue(cancel.contains(view.bounds(R.id.call_card_pill_cancel)))
                assertFalse(Rect.intersects(cancel, view.bounds(R.id.call_card_mute)))
                // A touch reaches a view only inside each of its parents.
                var parent = view.findViewById<View>(R.id.call_card_cancel).parent
                while (parent is View && parent !== view) {
                    assertTrue("cut by a parent", view.bounds(parent as View).contains(cancel))
                    parent = parent.parent
                }
            }
        }
    }

    private fun View.bounds(id: Int): Rect = bounds(findViewById<View>(id))

    private fun View.bounds(child: View): Rect = Rect(0, 0, child.width, child.height).also { (this as ViewGroup).offsetDescendantRectToMyCoords(child, it) }

    /** The card's expanded and collapsed views, laid out, and drawn to PNG if they have a [name]. */
    private fun render(card: CallCard, name: String?, headphones: Boolean, width: Int = 380): List<View> {
        val context: Context = ApplicationProvider.getApplicationContext()
        val route = if (headphones) CallCardViews.Route(CallCardViews.Output.HEADPHONES, name = "AirPods Pro") else null
        val intents = CallCardViews.Intents(null, null, null, null, null, null)
        val views = CallCardViews(context, card, route, intents) { still -> stills[still.file] }
        val notification = NotificationCompat.Builder(context, "call-card")
            .setSmallIcon(R.drawable.ic_call_notification)
            .setShowWhen(false)
            .setStyle(NotificationCompat.DecoratedCustomViewStyle())
            .setCustomContentView(views.collapsed())
            .setCustomBigContentView(views.expanded())
            .build()
        return listOf(save(notification, name?.let { "$it-expanded" }, collapsed = false, width), save(notification, name?.let { "$it-collapsed" }, collapsed = true, width))
    }

    private fun publicVersion(): Notification {
        val context: Context = ApplicationProvider.getApplicationContext()
        return NotificationCompat.Builder(context, "call-card")
            .setSmallIcon(R.drawable.ic_call_notification)
            .setContentText(context.getString(R.string.call_notification_text))
            .setShowWhen(false)
            .build()
    }

    /** The notification as the platform's template draws it, on the shade's colour, [dp] wide (the design's 380); only laid out without a [name]. */
    private fun save(notification: Notification, name: String?, collapsed: Boolean, dp: Int = 380): View {
        val context: Context = ApplicationProvider.getApplicationContext()
        val builder = Notification.Builder.recoverBuilder(context, notification)
        val remote: RemoteViews = if (collapsed) builder.createContentView() else builder.createBigContentView()
        val parent = FrameLayout(context)
        val view = remote.apply(context, parent)
        parent.addView(view)
        val density = context.resources.displayMetrics.density
        val width = (dp * density).toInt()
        parent.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.AT_MOST))
        parent.layout(0, 0, parent.measuredWidth, parent.measuredHeight)
        if (name == null) return parent
        val bitmap = Bitmap.createBitmap(parent.measuredWidth, parent.measuredHeight.coerceAtLeast(1), Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(if (night(context)) SHADE_DARK else SHADE_LIGHT)
        parent.draw(canvas)
        // Freed here, on the test thread, not left to the garbage collector: the native bitmaps of ~50 renders would otherwise be
        // released by the JVM's cleaner thread. A hypothesis for the executor's intermittent SIGSEGV (#532), not a proven cause.
        try {
            FileOutputStream(File(out, "$name.png")).use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        } finally {
            bitmap.recycle()
        }
        return parent
    }

    private fun night(context: Context): Boolean =
        context.resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK ==
            android.content.res.Configuration.UI_MODE_NIGHT_YES

    private fun card(phase: CallCard.Phase, muted: Boolean) = CallCard(
        title = "Globo del escenario",
        muted = muted,
        phase = phase,
        canSkip = phase == CallCard.Phase.SPEAKING,
        canCancelSend = phase == CallCard.Phase.LISTENING || phase == CallCard.Phase.TRANSCRIBING,
        model = "Opus 5.5",
        machine = "mac-studio",
        workingSince = if (phase == CallCard.Phase.WORKING) System.currentTimeMillis() - 102_000 else null,
        still = CallCard.Still("straw-hat", 1.3),
        others = listOf(CallCard.Still("bunny-headphones", 1.35), CallCard.Still("wizard-hat", 1.4)),
        conversationCount = 3,
        words = CallCard.Words(
            state = STATES.getValue(phase),
            mute = "Silenciar",
            unmute = "Activar micrófono",
            skip = "Saltar",
            skipName = "Saltar lo que está sonando",
            cancelSend = "Cancelar envío",
            hangUp = "Colgar",
            route = "Salida de audio: {route}",
            speaker = "Altavoz",
            conversations = "Conversaciones (3)",
        ),
    )

    private fun load(name: String): Bitmap =
        javaClass.classLoader!!.getResourceAsStream("stills/$name.png").use { BitmapFactory.decodeStream(it) }

    private companion object {
        val PHASES = listOf(
            CallCard.Phase.IDLE, CallCard.Phase.LISTENING, CallCard.Phase.TRANSCRIBING, CallCard.Phase.WORKING,
            CallCard.Phase.SPEAKING, CallCard.Phase.HOLDING, CallCard.Phase.OFFLINE, CallCard.Phase.SAID,
        )
        /** The page's words in Spanish, as the design's renders show them. */
        val STATES = mapOf(
            CallCard.Phase.IDLE to "En reposo",
            CallCard.Phase.LISTENING to "Escuchándote",
            CallCard.Phase.TRANSCRIBING to "Transcribiendo…",
            CallCard.Phase.WORKING to "Trabajando",
            CallCard.Phase.SPEAKING to "Hablando",
            CallCard.Phase.HOLDING to "No puede recibir",
            CallCard.Phase.OFFLINE to "Desconectada",
            // Your words just sent: the page has no word for them.
            CallCard.Phase.SAID to "",
        )
        val NAMED = listOf(CallCard.Phase.IDLE, CallCard.Phase.WORKING, CallCard.Phase.SPEAKING, CallCard.Phase.HOLDING, CallCard.Phase.OFFLINE)
        /** Each language's words for [NAMED], then skip. */
        val LANGUAGES = mapOf(
            "es" to listOf("En reposo", "Trabajando", "Hablando", "No puede recibir", "Desconectada", "Saltar"),
            "en" to listOf("Resting", "Working", "Speaking", "Can't receive", "Offline", "Skip"),
            "de" to listOf("Ruht", "Arbeitet", "Spricht", "Kein Empfang", "Offline", "Überspringen"),
            "fr" to listOf("Au repos", "Au travail", "Parle", "Ne peut pas recevoir", "Hors ligne", "Passer"),
            "hi" to listOf("आराम कर रहा है", "काम कर रहा है", "बोल रहा है", "संदेश नहीं ले सकता", "ऑफ़लाइन", "छोड़ें"),
            "it" to listOf("A riposo", "Al lavoro", "Sta parlando", "Non può ricevere", "Offline", "Salta"),
            "ja" to listOf("休止中", "作業中", "発話中", "受信できません", "オフライン", "スキップ"),
            "ko" to listOf("쉬는 중", "작업 중", "말하는 중", "받을 수 없음", "오프라인", "건너뛰기"),
            "pl" to listOf("W spoczynku", "Pracuje", "Mówi", "Nie może odbierać", "Rozłączona", "Pomiń"),
            "pt-BR" to listOf("Descansando", "Trabalhando", "Falando", "Não pode receber", "Offline", "Pular"),
            "zh-Hans" to listOf("空闲", "工作中", "正在说话", "无法接收", "离线", "跳过"),
        )
        /** The design's notification panel: rgba(247, 242, 250, .94) and rgba(43, 41, 48, .94), opaque here. */
        val SHADE_LIGHT = Color.rgb(247, 242, 250)
        val SHADE_DARK = Color.rgb(43, 41, 48)
    }
}
