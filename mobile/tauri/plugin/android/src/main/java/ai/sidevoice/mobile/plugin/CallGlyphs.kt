package ai.sidevoice.mobile.plugin

/**
 * The states' icons on the card, a family of thin lines: the `ic_state_*` drawables, whose paths are the Live Activity's
 * (LineGlyph.swift). [work] chooses among the forms of working, as `WorkGlyph` does there.
 */
internal object CallGlyphs {
    /** What says that the agent is working. */
    enum class Work(val glyph: Int) {
        AGENT(R.drawable.ic_state_working_agent),
        HAMMER(R.drawable.ic_state_working_hammer),
        TERMINAL(R.drawable.ic_state_working_terminal),
    }

    var work = Work.HAMMER

    /** The icon of [phase]; null where the state keeps its dot. */
    fun of(phase: CallCard.Phase): Int? = when (phase) {
        CallCard.Phase.LISTENING -> R.drawable.ic_state_listening
        CallCard.Phase.TRANSCRIBING -> R.drawable.ic_state_transcribing
        CallCard.Phase.WORKING -> work.glyph
        CallCard.Phase.SPEAKING -> R.drawable.ic_state_speaking
        CallCard.Phase.IDLE, CallCard.Phase.SAID, CallCard.Phase.HOLDING, CallCard.Phase.OFFLINE -> null
    }
}
