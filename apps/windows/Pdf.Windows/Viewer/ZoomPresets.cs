using Pdf.Windows.Localization;

namespace Pdf.Windows.Viewer;

/// <summary>One entry of the zoom percentage's menu.</summary>
/// <param name="Id">"fit-width", "fit-page" or the percentage, e.g. "150".</param>
/// <param name="Zoom">The zoom it sets.</param>
public sealed record ZoomPreset(string Id, ZoomSetting Zoom);

/// <summary>
/// The zoom presets the toolbar's percentage opens (GTK #733
/// <c>ZOOM_PRESETS</c>): the two fit modes, then fixed sizes.
/// </summary>
public static class ZoomPresets
{
    /// <summary>In menu order.</summary>
    public static readonly IReadOnlyList<ZoomPreset> All =
    [
        new("fit-width", ZoomSetting.FitWidth),
        new("fit-page", ZoomSetting.FitPage),
        .. new[] { 50, 75, 100, 125, 150, 200, 300, 400 }
            .Select(percent => new ZoomPreset(percent.ToString(System.Globalization.CultureInfo.InvariantCulture), ZoomSetting.Custom(percent / 100.0))),
    ];

    /// <summary>The fit modes by the name their buttons carry, the fixed sizes as the readout shows them.</summary>
    public static string Label(ZoomPreset preset) => preset.Id switch
    {
        "fit-width" => I18n.T("editor-fit-width"),
        "fit-page" => I18n.T("editor-fit-page"),
        var percent => $"{percent}%",
    };
}
