package ai.sidevoice.mobile.plugin

import android.app.Notification
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.view.View
import android.widget.FrameLayout
import android.widget.RemoteViews
import androidx.core.app.NotificationCompat
import androidx.test.core.app.ApplicationProvider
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

    /** The state in words, as its icon and as its icon with its word ([CallCardViews.StateDisplay]), every state, in Spanish and English, light and dark: what
     *  the versions of the card are compared by. */
    @Test
    fun bothStateDisplays() {
        ApplicationProvider.getApplicationContext<Context>().applicationInfo.nonLocalizedLabel = "Sidevoice"
        for (night in listOf(false, true)) {
            RuntimeEnvironment.setQualifiers(if (night) "+night" else "+notnight")
            val appearance = if (night) "dark" else "light"
            for ((version, display) in listOf("words" to CallCardViews.StateDisplay.WORDS, "icon" to CallCardViews.StateDisplay.ICON, "named" to CallCardViews.StateDisplay.NAMED)) {
                for (phase in PHASES + CallCard.Phase.SAID) {
                    val card = card(phase, false)
                    render(card, "$version-${phase.wire}-es-$appearance", headphones = true, display = display)
                    render(english(card), "$version-${phase.wire}-en-$appearance", headphones = true, display = display)
                }
                render(card(CallCard.Phase.TRANSCRIBING, false).copy(canCancelSend = false), "$version-transcribing-no-cancel-$appearance", headphones = true, display = display)
            }
        }
    }

    /** The icon with its word in every language of the app (the page's words: sidevoice-web, i18n/locales), and a title short
     *  enough for the collapsed card to say the word too. */
    @Test
    fun namedIconsInEveryLanguage() {
        ApplicationProvider.getApplicationContext<Context>().applicationInfo.nonLocalizedLabel = "Sidevoice"
        RuntimeEnvironment.setQualifiers("+notnight")
        val named = CallCardViews.StateDisplay.NAMED
        for ((language, words) in LANGUAGES) {
            val working = card(CallCard.Phase.WORKING, false).let { it.copy(workingSince = System.currentTimeMillis() - 4_000_000, words = it.words.copy(state = words[0])) }
            val speaking = card(CallCard.Phase.SPEAKING, false).let { it.copy(words = it.words.copy(state = words[1], skip = words[2])) }
            render(working, "named-all-working-$language", headphones = true, display = named)
            render(speaking, "named-all-speaking-$language", headphones = true, display = named)
        }
        // The narrowest common phone (360 dp), with headphones and without.
        RuntimeEnvironment.setQualifiers("+w360dp")
        for (headphones in listOf(true, false)) {
            val name = if (headphones) "headphones" else "no-headphones"
            render(card(CallCard.Phase.WORKING, false), "named-narrow-working-$name", headphones, display = named, width = 328)
            render(card(CallCard.Phase.SPEAKING, false), "named-narrow-speaking-$name", headphones, display = named, width = 328)
        }
        RuntimeEnvironment.setQualifiers("+w412dp")
        render(card(CallCard.Phase.WORKING, false).copy(title = "Landing"), "named-short-working", headphones = true, display = named)
        render(card(CallCard.Phase.SPEAKING, false).copy(title = "Landing"), "named-short-speaking", headphones = true, display = named)
    }

    private fun english(card: CallCard) = card.copy(
        title = "Stage balloon",
        words = card.words.copy(
            state = ENGLISH.getValue(card.phase), mute = "Mute", unmute = "Unmute", skip = "Skip", skipName = "Skip what is playing",
            cancelSend = "Cancel sending", hangUp = "Hang up", conversations = "Conversations (3)",
        ),
    )

    private fun render(card: CallCard, name: String, headphones: Boolean, display: CallCardViews.StateDisplay = CallCardViews.STATE_DISPLAY, width: Int = 380) {
        val context: Context = ApplicationProvider.getApplicationContext()
        val route = if (headphones) CallCardViews.Route(CallCardViews.Output.HEADPHONES, name = "AirPods Pro") else null
        val intents = CallCardViews.Intents(null, null, null, null, null, null)
        val views = CallCardViews(context, card, route, intents, { still -> stills[still.file] }, display)
        val notification = NotificationCompat.Builder(context, "call-card")
            .setSmallIcon(R.drawable.ic_call_notification)
            .setShowWhen(false)
            .setStyle(NotificationCompat.DecoratedCustomViewStyle())
            .setCustomContentView(views.collapsed())
            .setCustomBigContentView(views.expanded())
            .build()
        save(notification, "$name-expanded", collapsed = false, width)
        save(notification, "$name-collapsed", collapsed = true, width)
    }

    private fun publicVersion(): Notification {
        val context: Context = ApplicationProvider.getApplicationContext()
        return NotificationCompat.Builder(context, "call-card")
            .setSmallIcon(R.drawable.ic_call_notification)
            .setContentText(context.getString(R.string.call_notification_text))
            .setShowWhen(false)
            .build()
    }

    /** The notification as the platform's template draws it, on the shade's colour, [dp] wide (the design's 380). */
    private fun save(notification: Notification, name: String, collapsed: Boolean, dp: Int = 380) {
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
            CallCard.Phase.SPEAKING, CallCard.Phase.HOLDING, CallCard.Phase.OFFLINE,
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
            // Your words just sent have no state line (D-LA-SAID-PRECEDENCE): the page sends none.
            CallCard.Phase.SAID to "",
        )
        val ENGLISH = mapOf(
            CallCard.Phase.IDLE to "Resting",
            CallCard.Phase.LISTENING to "Listening to you",
            CallCard.Phase.TRANSCRIBING to "Transcribing…",
            CallCard.Phase.WORKING to "Working",
            CallCard.Phase.SPEAKING to "Speaking",
            CallCard.Phase.HOLDING to "Can't receive",
            CallCard.Phase.OFFLINE to "Offline",
            CallCard.Phase.SAID to "",
        )
        /** Working, speaking and skip. */
        val LANGUAGES = mapOf(
            "de" to listOf("Arbeitet", "Spricht", "Überspringen"), "fr" to listOf("Au travail", "Parle", "Passer"),
            "hi" to listOf("काम कर रहा है", "बोल रहा है", "छोड़ें"), "it" to listOf("Al lavoro", "Sta parlando", "Salta"),
            "ja" to listOf("作業中", "発話中", "スキップ"), "ko" to listOf("작업 중", "말하는 중", "건너뛰기"),
            "pl" to listOf("Pracuje", "Mówi", "Pomiń"), "pt-BR" to listOf("Trabalhando", "Falando", "Pular"),
            "zh-Hans" to listOf("工作中", "正在说话", "跳过"),
        )
        /** The design's notification panel: rgba(247, 242, 250, .94) and rgba(43, 41, 48, .94), opaque here. */
        val SHADE_LIGHT = Color.rgb(247, 242, 250)
        val SHADE_DARK = Color.rgb(43, 41, 48)
    }
}
