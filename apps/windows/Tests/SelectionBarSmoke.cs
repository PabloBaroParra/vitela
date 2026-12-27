using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in harness for the bar beside selected text (GTK #768, #868, #870). It
/// invokes the buttons through UI Automation, so it injects no input and never
/// takes the focus from another window. It does not press Copy, which would
/// replace the clipboard. Set VITELA_SMOKE_OUTPUT to an existing directory for
/// its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = Path.Combine(output, "selection-bar-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.AppWindow.Show(activateWindow: false);
        try
        {
            await _window.SelectionBarSmokeAsync();
            File.AppendAllText(log, "PASS the bar shows beside a finished selection, inside the page view, follows scrolling and zoom, and hides while a tool is armed, when dismissed and for a click; a picked colour keeps the bar and the selection; Highlight marks the lines in it and hides the bar; a dragged mark takes it too, and Restyle adds to the recent colours; Find in document searches for the selected words, across lines too; Edit text opens the editor; a document that refuses annotations greys the marks out.");
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.CloseAfterSelectionBarSmoke(); }
    }
}

public sealed partial class MainWindow
{
    internal void CloseAfterSelectionBarSmoke()
    {
        _approvedClose = true;
        if (!_windowClosed) Close();
    }

    internal async Task SelectionBarSmokeAsync()
    {
        // Its own file: the reader's real presets are neither read nor changed.
        var presetFile = System.IO.Path.Combine(Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")!, "drawing-presets.txt");
        File.Delete(presetFile);
        UseDrawingPresets(new DrawingPresetStore(presetFile));
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        bool Shown() => SelectionActionsBar.Visibility == Visibility.Visible;
        Button Bar(string label) => SelectionActionsButtons.Children.OfType<Button>().Single(button => Equals(button.Content, label));
        static T? Named<T>(DependencyObject parent, string name) where T : FrameworkElement
        {
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
            {
                var child = VisualTreeHelper.GetChild(parent, i);
                if ((child is T match && match.Name == name ? match : Named<T>(child, name)) is { } found) return found;
            }
            return null;
        }
        void Press(string label) => ((IInvokeProvider)new ButtonAutomationPeer(Bar(label)).GetPattern(PatternInterface.Invoke)).Invoke();
        // Opens More and chooses the entry.
        async Task More(string label)
        {
            var menu = (MenuFlyout)Bar("⋯").Flyout;
            menu.ShowAt(Bar("⋯"));
            await Wait(() => menu.IsOpen, "More did not open");
            var item = menu.Items.OfType<MenuFlyoutItem>().Single(entry => entry.Text == label);
            Check(item.IsEnabled, label + " is disabled");
            new MenuFlyoutItemAutomationPeer(item).Invoke();
            menu.Hide();
            await Wait(() => !menu.IsOpen, "More did not close");
            await Task.Delay(300);
        }

        await Wait(() => _shellInitialized && Content.XamlRoot is not null, "Shell not loaded");
        await OpenDocumentAsync(SampleDisplayName, await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => _slots.Count > 0 && _annotationState?.EditingAllowed == true && ContentEditButton.IsEnabled, "The sample did not open for editing");
        await EnsurePageCharactersAsync(0);
        var run = (await _facade.PageTextEditTargetsAsync(_session!.SessionId, 0)).Value!.Where(text => text.Text.Trim().Length > 4).MaxBy(text => text.Bounds.Y)!;
        var line = run.Bounds;
        async Task Select()
        {
            // What a drag leaves when the button comes up.
            _textSelection = new TextDrag(0, new(line.X, line.Y + line.Height / 2), new(line.X + line.Width, line.Y + line.Height / 2));
            RedrawSelection();
            OfferSelectionBar();
            await Wait(Shown, "The bar did not show beside the selection");
        }
        (double X, double Y) At() => (Canvas.GetLeft(SelectionActionsBar), Canvas.GetTop(SelectionActionsBar));

        await Select();
        SelectionActionsBar.UpdateLayout();
        var at = At();
        Check(at.X >= 0 && at.Y >= 0 && at.X + SelectionActionsBar.ActualWidth <= QuickActionsLayer.ActualWidth + 1
            && at.Y + SelectionActionsBar.ActualHeight <= QuickActionsLayer.ActualHeight + 1, $"The bar is outside the page view at {at}");
        Check(AutomationProperties.GetName(SelectionActionsBar) == "Selected text actions", "The bar has no accessible name");
        PageScroller.ChangeView(null, PageScroller.VerticalOffset + 30, null, disableAnimation: true);
        await Wait(() => Math.Abs(At().Y - (at.Y - 30)) <= 1.5, $"The bar did not follow a 30 px scroll from {at}: {At()}");
        PageScroller.ChangeView(null, PageScroller.ScrollableHeight, null, disableAnimation: true);
        await Wait(() => !Shown(), "The bar stays when its text is scrolled away");
        PageScroller.ChangeView(null, 0, null, disableAnimation: true);
        await Wait(Shown, "The bar did not come back with its text");

        var home = At();
        ApplyZoom(ZoomPresets.All.Single(preset => ZoomPresets.Label(preset) == "200%").Zoom);
        await Wait(() => Shown() && Math.Abs(At().Y - home.Y) > 20, $"The bar did not follow the zoom from {home}: {At()}");
        Arm(AnnotationKind.Ink);
        await Wait(() => !Shown(), "An armed tool keeps the bar");
        Arm(null);
        await Wait(Shown, "Disarming did not bring the bar back");
        Check(DismissSelectionBar() && !Shown() && SelectedTextPage() == 0, "Dismissing the bar must keep the text selected");
        UpdateViewport(intermediate: false);
        await Task.Delay(100);
        Check(!Shown() && !DismissSelectionBar(), "A dismissed bar came back");

        await Select();
        _textSelection = new TextDrag(0, new(line.X, line.Y), new(line.X, line.Y));
        RedrawSelection();
        OfferSelectionBar();
        await Wait(() => !Shown(), "A click that selects nothing leaves the bar up");
        await Select();
        var state = _annotationState!;
        _annotationState = state with { EditingAllowed = false };
        RefreshSelectionBar();
        Check(Shown() && !Bar("Highlight").IsEnabled && !Bar("Note").IsEnabled && Bar("Copy").IsEnabled, "A document that refuses annotations does not grey the marks out");
        _annotationState = state;
        RefreshSelectionBar();

        var color = _selectionMarkButtons[0];
        Check(AutomationProperties.GetName(color) == "Markup color: Yellow", "The colour button does not name its colour");
        async Task<List<Button>> Swatches(bool open = true)
        {
            var flyout = (Flyout)color.Flyout;
            await Task.Delay(300); // A flyout still closing does not open again.
            if (open) flyout.ShowAt(color); else flyout.Hide();
            await Wait(() => flyout.IsOpen == open, "The colour choices did not " + (open ? "open" : "close"));
            return [.. ((StackPanel)flyout.Content).Children.OfType<StackPanel>().SelectMany(row => row.Children.OfType<Button>())];
        }
        // Next annotation can select a mark while the bar is up.
        _annotationState = state with { Annotations = [new Annotation(ulong.MaxValue, 0, AnnotationKind.Shape, new(10, 10, 20, 20), MarkupColors.Presets[0].Color, [])] };
        _selectedAnnotationId = ulong.MaxValue;
        UpdateAnnotationControls(_annotationState);
        Check(AnnotationColorButton.IsEnabled && !_recentColorsButton.IsEnabled, "The recent colours are offered before any was used");
        var blue = (await Swatches()).Single(swatch => AutomationProperties.GetName(swatch) == "Blue");
        ((IInvokeProvider)new ButtonAutomationPeer(blue).GetPattern(PatternInterface.Invoke)).Invoke();
        await Wait(() => !((Flyout)color.Flyout).IsOpen, "Picking a colour leaves the choices open");
        Check(Shown() && SelectedTextLines().Count > 0 && AutomationProperties.GetName(color) == "Markup color: Blue", "Picking a colour lost the bar or the selection");
        void CheckRemembered(string what)
        {
            var nextRun = new MarkupColors();
            new DrawingPresetStore(presetFile).Load(new DrawingStyles(), nextRun);
            Check(nextRun.Recent.SequenceEqual(_markupColors.Recent), what + " did not remember its colour");
        }
        CheckRemembered("The colour button");
        Check(_recentColorsButton.IsEnabled, "The first recent colour does not enable their menu");
        _annotationState = state;
        _selectedAnnotationId = null;
        UpdateAnnotationControls(_annotationState);
        Check((await Swatches()).Count == MarkupColors.Presets.Count + 1, "The picked colour is not among the recent ones");
        await Swatches(open: false);

        var lines = SelectedTextLines();
        Press("Highlight");
        await Wait(() => !_isBusy && _annotationState!.Annotations.Count == lines.Count, "Highlight did not mark the lines");
        Check(!Shown() && _annotationState!.Annotations.All(mark => mark.Kind == AnnotationKind.Highlight && mark.Color == MarkupColors.Presets[2].Color), "Highlight left the bar up or made another mark");

        // What a drag with an armed tool leaves when the button comes up.
        await CommitPlacementAsync(0, AnnotationKind.Underline, new PointerDrag(0, new(40, 80), null, AnnotationKind.Underline, null) { Current = new(140, 95) });
        var dragged = _annotationState!.Annotations.Last();
        Check(dragged.Kind == AnnotationKind.Underline && dragged.Color == MarkupColors.Presets[2].Color, "A dragged mark does not take the picked colour");
        _selectedAnnotationId = dragged.Id;
        UpdateAnnotationControls(_annotationState);
        AnnotationColorButton_Click(AnnotationColorButton, new RoutedEventArgs());
        ContentDialog? Restyling() => VisualTreeHelper.GetOpenPopupsForXamlRoot(Content.XamlRoot).Select(popup => popup.Child).OfType<ContentDialog>().FirstOrDefault();
        await Wait(() => Restyling()?.Content is ColorPicker, "Restyle did not ask for a colour");
        ((ColorPicker)Restyling()!.Content).Color = global::Windows.UI.Color.FromArgb(255, 1, 2, 3);
        await Task.Delay(300);
        ((IInvokeProvider)new ButtonAutomationPeer(Named<Button>(Restyling()!, "PrimaryButton")!).GetPattern(PatternInterface.Invoke)).Invoke();
        await Wait(() => !_isBusy && !_dialogOpen, "Restyle did not finish");
        Check(_markupColors.Recent[0] == new AnnotationColor(1, 2, 3) && _markupColors.Current == MarkupColors.Presets[2].Color, "Restyle's colour must be recent, not the one new marks take");
        CheckRemembered("Restyle");

        // The recent colours beside Restyle recolour the selected annotation, one undo step each.
        async Task PickRecent(string name)
        {
            var flyout = (Flyout)_recentColorsButton.Flyout;
            await Task.Delay(300);
            flyout.ShowAt(_recentColorsButton);
            await Wait(() => flyout.IsOpen, "The recent colours did not open");
            var swatches = ((StackPanel)flyout.Content).Children.OfType<Button>().ToList();
            Check(swatches.Select(AutomationProperties.GetName).SequenceEqual(_markupColors.Recent.Select(ColorName)), "The menu does not show the recent colours, newest first");
            ((IInvokeProvider)new ButtonAutomationPeer(swatches.Single(swatch => AutomationProperties.GetName(swatch) == name)).GetPattern(PatternInterface.Invoke)).Invoke();
            await Wait(() => !flyout.IsOpen && !_isBusy, "Picking a recent colour did not finish");
        }
        AnnotationColor Marked() => _annotationState!.Annotations.Single(annotation => annotation.Id == dragged.Id).Color!;
        Check(_recentColorsButton.IsEnabled && Marked() == new AnnotationColor(1, 2, 3), "The recent colours are not offered for a mark");
        await PickRecent("Blue");
        Check(Marked() == MarkupColors.Presets[2].Color && _markupColors.Recent[0] == MarkupColors.Presets[2].Color, "A recent colour did not recolour the mark");
        CheckRemembered("The recent colours menu");
        await PickRecent("Blue");
        await ApplyHistoryAndMetadataAsync(true);
        Check(Marked() == new AnnotationColor(1, 2, 3), "A recent colour is more than one undo step, or its own colour is one");
        await PickRecent("Blue");

        // Recolor in the annotation's right-click menu, as it is really built.
        ShowContextMenu(new(PageScroller, null, AnnotationMenuSections()));
        await Wait(() => _contextMenu?.IsOpen == true, "The annotation menu did not open");
        var recolor = _contextMenu!.Items.OfType<MenuFlyoutSubItem>().Single();
        var choices = recolor.Items.OfType<MenuFlyoutItem>().ToList();
        Check(recolor.IsEnabled && choices.Select(item => item.Text).SequenceEqual(["Yellow", "Green", "Blue", "Pink", "Red", "#010203", "Other color…"]), "Recolor offers " + string.Join(", ", choices.Select(item => item.Text)));
        Check(((SolidColorBrush)choices[1].Icon.Foreground).Color == global::Windows.UI.Color.FromArgb(255, 0x7E, 0xD3, 0x21) && choices[^1].Icon is null, "A colour does not show itself");
        ((IInvokeProvider)new MenuFlyoutItemAutomationPeer(choices[1]).GetPattern(PatternInterface.Invoke)).Invoke();
        await Wait(() => !_isBusy && Marked() == MarkupColors.Presets[1].Color, "Recolor did not recolour the mark");
        await ApplyHistoryAndMetadataAsync(true);
        Check(Marked() == MarkupColors.Presets[2].Color, "Recolor is more than one undo step");
        _contextMenu?.Hide();
        await Wait(() => _contextMenu is null, "The annotation menu did not close");
        _selectedAnnotationId = null;
        UpdateAnnotationControls(_annotationState);
        Check(!_recentColorsButton.IsEnabled && !RecolorEntry().Enabled, "The recent colours are offered with nothing selected");

        await Select();
        _textSelection = _textSelection!.Value with { Focus = new(line.X + line.Width, line.Y - line.Height * 3) };
        Check(SelectedTextLines().Count > 1, "The selection does not span lines");
        await More("Find in document");
        await Wait(() => !_searchPending && SearchResultsList.Items.Count > 0, "Find found nothing across lines: " + SearchStatus.Text);
        _documentFindFlyout.Hide();
        await Select();
        var words = SelectionBar.Query(SelectedText()!);
        await More("Find in document");
        await Wait(() => !_searchPending && SearchResultsList.Items.Count > 0, $"Find found nothing for '{words}': {SearchStatus.Text}");
        Check(SearchBox.Text == words && !Shown(), $"Find looked for '{SearchBox.Text}'");
        _documentFindFlyout.Hide();

        await Select();
        await More("Edit text");
        await Wait(() => _pump.Box is not null, "Edit text opened no editor: " + AnnotationStatus.Text);
        Check(_contentEditMode && !Shown(), "Edit content keeps the reading bar");
        SetContentEditMode(false);
        await Wait(() => _pump.Box is null, "The editor did not close");
    }
}
