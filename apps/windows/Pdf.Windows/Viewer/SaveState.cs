namespace Pdf.Windows.Viewer;

/// <summary>What the status bar says about the document in front (GTK #900 <c>save_state.rs</c>).</summary>
public enum SaveState
{
    /// <summary>The document matches the file it was opened from or last saved to.</summary>
    Saved,
    /// <summary>It carries changes its file does not.</summary>
    Unsaved,
    /// <summary>A write of it (save, sign, protect) has started and has not landed yet.</summary>
    Saving,
    /// <summary>No file behind it (a new blank document, the sample) and no changes: "Saved" would claim a file that does not exist.</summary>
    NotSavedYet,
}

/// <summary>Which state applies and how it reads.</summary>
public static class SaveStates
{
    /// <summary>
    /// The state of the document in front. A write in flight outranks the rest:
    /// what is being written is about to be the file.
    /// </summary>
    public static SaveState Of(bool hasFile, bool unsaved, bool writing) =>
        writing ? SaveState.Saving
        : unsaved ? SaveState.Unsaved
        : hasFile ? SaveState.Saved
        : SaveState.NotSavedYet;

    /// <summary>The message that names <paramref name="state"/>.</summary>
    public static string Key(this SaveState state) => state switch
    {
        SaveState.Saved => "save-state-saved",
        SaveState.Unsaved => "save-state-unsaved",
        SaveState.Saving => "save-state-saving",
        SaveState.NotSavedYet => "save-state-not-saved-yet",
        _ => throw new ArgumentOutOfRangeException(nameof(state), state, null),
    };
}
