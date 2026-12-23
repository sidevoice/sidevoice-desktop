package ai.sidevoice.mobile.plugin

/**
 * The states' icons on the card, a family of thin lines: the `ic_state_*` drawables, whose paths are the Live Activity's
 * (LineGlyph.swift). [voice] and [work] choose among their forms, as `VoiceGlyphs` and `WorkGlyph` do there.
 */
internal object CallGlyphs {
    /** The person's turn, the same form as the app's own pill: five bars, or a microphone with a fine wave. */
    enum class Voice(val listening: Int, val transcribing: Int) {
        BARS(R.drawable.ic_state_listening_bars, R.drawable.ic_state_transcribing_bars),
        MIC(R.drawable.ic_state_listening_mic, R.drawable.ic_state_transcribing_mic),
    }

    /** What says that the agent is working. */
    enum class Work(val glyph: Int) {
        AGENT(R.drawable.ic_state_working_agent),
        HAMMER(R.drawable.ic_state_working_hammer),
        TERMINAL(R.drawable.ic_state_working_terminal),
    }

    var voice = Voice.BARS
    var work = Work.HAMMER

    /** The icon of [phase]; null where the state keeps its dot. */
    fun of(phase: CallCard.Phase): Int? = when (phase) {
        CallCard.Phase.LISTENING -> voice.listening
        CallCard.Phase.TRANSCRIBING -> voice.transcribing
        CallCard.Phase.WORKING -> work.glyph
        CallCard.Phase.SPEAKING -> R.drawable.ic_state_speaking
        CallCard.Phase.IDLE, CallCard.Phase.SAID, CallCard.Phase.HOLDING, CallCard.Phase.OFFLINE -> null
    }
}
