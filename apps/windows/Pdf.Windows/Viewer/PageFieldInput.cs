using System.Globalization;

namespace Pdf.Windows.Viewer;

/// <summary>What ending the typing in the page field does.</summary>
/// <param name="GoTo">The page index to go to, or null to stay.</param>
/// <param name="Text">What the field shows afterwards.</param>
/// <param name="ToCanvas">Whether the focus leaves the field for the canvas.</param>
public readonly record struct PageFieldOutcome(int? GoTo, string Text, bool ToCanvas);

/// <summary>
/// The toolbar's page number field (GTK #733 <c>page_field.rs</c>), free of
/// any WinUI type. The field reads the first page on screen; going to another
/// page is typing its number and pressing Enter.
///
/// Enter on a page that exists goes there and hands the focus to the canvas.
/// Enter on anything else — not a number, page 0, past the last page — goes
/// nowhere, puts the current page back and keeps the field for another try.
/// Escape puts the current page back and hands the focus to the canvas, and
/// leaving the field puts it back too, so it never keeps a number the view is
/// not on. A scroll never overwrites a number being typed: while the field
/// has the focus and its text differs from what it was last shown, the view's
/// page is not written.
/// </summary>
public sealed class PageFieldInput
{
    private bool _focused;
    /// <summary>The text the field was last given; anything else in it was typed.</summary>
    private string _shown = "";

    /// <summary>
    /// The page index <paramref name="text"/> names in a document of
    /// <paramref name="pageCount"/> pages: the one-based number the user reads,
    /// surrounding blanks allowed, ASCII digits only. Null for anything that is
    /// not a page of this document.
    /// </summary>
    public static int? Parse(string? text, int pageCount)
    {
        var trimmed = text?.Trim();
        if (string.IsNullOrEmpty(trimmed) || !trimmed.All(char.IsAsciiDigit)) return null;
        if (!int.TryParse(trimmed, NumberStyles.None, CultureInfo.InvariantCulture, out var number)) return null;
        return number >= 1 && number <= pageCount ? number - 1 : null;
    }

    /// <summary>The number page <paramref name="pageIndex"/> reads as.</summary>
    public static string Display(int pageIndex) => (pageIndex + 1).ToString(CultureInfo.InvariantCulture);

    /// <summary>The field took or lost the keyboard focus.</summary>
    public void Focus(bool focused) => _focused = focused;

    /// <summary>
    /// The view's first page moved to <paramref name="pageIndex"/>: the text
    /// to write into the field, or null to leave <paramref name="currentText"/>
    /// alone — it is a number being typed, or already the page.
    /// </summary>
    public string? Scrolled(int pageIndex, string currentText)
    {
        if (_focused && currentText != _shown) return null;
        return Show(Display(pageIndex), currentText);
    }

    /// <summary>Enter: the typed page, or the current one back for another try.</summary>
    public PageFieldOutcome Commit(string? text, int pageCount, int currentIndex)
    {
        if (Parse(text, pageCount) is { } target)
            return new PageFieldOutcome(target, Remember(Display(target)), ToCanvas: true);
        return new PageFieldOutcome(null, Remember(Display(currentIndex)), ToCanvas: false);
    }

    /// <summary>Escape: the typing is dropped and the focus handed to the canvas.</summary>
    public PageFieldOutcome Cancel(int currentIndex) => new(null, Remember(Display(currentIndex)), ToCanvas: true);

    /// <summary>The focus left the field: the typing is over, the current page goes back.</summary>
    public string Left(int currentIndex)
    {
        _focused = false;
        return Remember(Display(currentIndex));
    }

    private string? Show(string text, string currentText)
    {
        _shown = text;
        return currentText == text ? null : text;
    }

    private string Remember(string text) => _shown = text;
}
