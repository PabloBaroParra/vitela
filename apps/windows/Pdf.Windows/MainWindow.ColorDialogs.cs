using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;

namespace Pdf.Windows;

/// <summary>RGB-only native color selection; cancellation never mutates a target.</summary>
public sealed partial class MainWindow
{
    private async Task<AnnotationColor?> AskColorAsync(string title, AnnotationColor initial)
    {
        var picker = new ColorPicker
        {
            IsAlphaEnabled = false,
            Color = global::Windows.UI.Color.FromArgb(255, initial.R, initial.G, initial.B),
        };
        var dialog = new ContentDialog
        {
            XamlRoot = Content.XamlRoot, Title = title, Content = picker,
            PrimaryButtonText = I18n.T("editor-color-choose"), CloseButtonText = I18n.T("editor-color-cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        if (await ShowModalAsync(dialog) != ContentDialogResult.Primary) return null;
        return new AnnotationColor(picker.Color.R, picker.Color.G, picker.Color.B);
    }

    private readonly DropDownButton _recentColorsButton = new();

    /// <summary>The colours lately used, to give the selected annotation one without the dialog (GTK #846).</summary>
    private void BuildRecentColorsButton()
    {
        _recentColorsButton.Content = I18n.T("annotate-recent-colors");
        _recentColorsButton.IsEnabled = false;
        AutomationProperties.SetName(_recentColorsButton, I18n.T("annotate-recent-colors"));
        ToolTipService.SetToolTip(_recentColorsButton, I18n.T("annotate-recent-colors-tooltip"));
        var flyout = new Flyout();
        flyout.Opening += (_, _) => flyout.Content = ColorSwatches(flyout, _markupColors.Recent,
            async color => await RestyleSelectedAsync(_ => Task.FromResult<AnnotationColor?>(color)));
        _recentColorsButton.Flyout = flyout;
    }

    private async void AnnotationColorButton_Click(object sender, RoutedEventArgs e) =>
        await RestyleSelectedAsync(initial => AskColorAsync(I18n.T("annotate-color-title"), initial));

    /// <summary>Recolours the selected annotation with what <paramref name="choose"/> gives for its colour, as one undo step.</summary>
    private async Task RestyleSelectedAsync(Func<AnnotationColor, Task<AnnotationColor?>> choose)
    {
        if (_isBusy || _dialogOpen || !AnnotationColorButton.IsEnabled || _session is not { } session
            || _selectedAnnotationId is not { } id) return;
        var before = _annotationState?.Annotations.SingleOrDefault(a => a.Id == id);
        if (before?.Color is not { } initial || !SupportsRestyle(before.Kind)) return;
        SetBusy(true);
        try
        {
            var chosen = await choose(initial);
            if (chosen is null || chosen == initial || _session?.SessionId != session.SessionId
                || _selectedAnnotationId != id) return;
            var result = await _facade.RestyleAnnotationAsync(session.SessionId, before, chosen);
            if (_session?.SessionId != session.SessionId) return;
            if (!result.IsSuccess) { AnnotationStatus.Text = result.Error!.Message; return; }
            _annotationState = result.Value!;
            _markupColors.Remember(chosen);
            SaveDrawingPresets();
            AnnotationStatus.Text = I18n.T("annotate-restyled");
            RedrawAnnotations();
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }
}
