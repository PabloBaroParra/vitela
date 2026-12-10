namespace Pdf.Windows.Viewer;

/// <summary>A dialog's answer buttons, named as <c>ContentDialogButton</c> names them.</summary>
internal enum DialogButton { None, Primary, Secondary, Close }

/// <summary>
/// Which dialog answer the keyboard starts on (GTK #737/#738): a suggested,
/// harmless primary may be the default, a destructive answer never is, so
/// Enter cannot delete, discard or overwrite anything. The facade suite reads
/// every <c>ContentDialog</c> in the shell against <see cref="IsDestructive"/>.
/// </summary>
internal static class DialogDefaults
{
    /// <summary>The words that mark an answer as one that loses something.</summary>
    private static readonly string[] DestructiveWords = ["delete", "remove", "discard", "replace", "overwrite", "erase"];

    /// <summary>Whether the English <paramref name="label"/> of a button names a destructive answer.</summary>
    public static bool IsDestructive(string label) =>
        label.Split([' ', '…', '.', ',', ':'], StringSplitOptions.RemoveEmptyEntries)
            .Any(word => DestructiveWords.Contains(word.ToLowerInvariant()));

    /// <summary>
    /// The saved-signature offer's first focus. Delete is the first focusable
    /// control in the dialog's content, so without this it takes the focus
    /// and answers Enter itself. Use, or Draw new when the saved picture
    /// cannot be shown and Use is off.
    /// </summary>
    public static DialogButton SavedSignatureFocus(bool canUse) => canUse ? DialogButton.Primary : DialogButton.Secondary;
}
