package com.kingzcheung.xime.rime;

public final class RimeComposition {
    public final String input;
    public final String preedit;
    public final String committedText;
    public final RimeCandidate[] candidates;
    public final boolean hasNextPage;
    public final boolean hasPrevPage;
    public final boolean isAsciiMode;
    public final int caretPos;
    public final int preeditCursorPos;

    public RimeComposition(String input, String preedit, String committedText,
                           RimeCandidate[] candidates, boolean hasNextPage,
                           boolean hasPrevPage, boolean isAsciiMode,
                           int caretPos, int preeditCursorPos) {
        this.input = input;
        this.preedit = preedit;
        this.committedText = committedText;
        this.candidates = candidates;
        this.hasNextPage = hasNextPage;
        this.hasPrevPage = hasPrevPage;
        this.isAsciiMode = isAsciiMode;
        this.caretPos = caretPos;
        this.preeditCursorPos = preeditCursorPos;
    }
}
