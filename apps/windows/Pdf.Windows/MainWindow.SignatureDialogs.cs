using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>The two dialogs of Draw signature: the pad, and the offer of the remembered signature.</summary>
public sealed partial class MainWindow
{
    private sealed record DrawnPad(IReadOnlyList<IReadOnlyList<PadPoint>> Strokes, double StrokeWidth, bool Remember);

    private enum SavedSignatureChoice { Cancel, Use, DrawNew, Delete }

    /// <summary>
    /// The pad. <b>Use</b> stays disabled until a line exists, <b>Clear</b>
    /// wipes it without closing. <b>Remember on this PC</b> is ticked by default.
    /// Null when cancelled.
    /// </summary>
    private async Task<DrawnPad?> AskDrawnSignatureAsync()
    {
        var pad = new SignaturePadView();
        var remember = new CheckBox { Content = I18n.T("signature-remember-pc"), IsChecked = true };
        AutomationProperties.SetAutomationId(remember, "RememberSignatureCheckBox");
        var content = new StackPanel { Spacing = 8, MinWidth = 360 };
        content.Children.Add(pad);
        content.Children.Add(remember);
        var dialog = new ContentDialog
        {
            XamlRoot = Content.XamlRoot, Title = I18n.T("signature-pad-title"), Content = content,
            PrimaryButtonText = I18n.T("signature-use"), SecondaryButtonText = I18n.T("signature-clear"), CloseButtonText = I18n.T("signature-cancel"),
            DefaultButton = ContentDialogButton.Close, IsPrimaryButtonEnabled = false, IsSecondaryButtonEnabled = false,
        };
        pad.InkChanged += (_, _) =>
        {
            dialog.IsPrimaryButtonEnabled = pad.HasInk;
            dialog.IsSecondaryButtonEnabled = pad.HasContent;
        };
        dialog.SecondaryButtonClick += (_, args) =>
        {
            args.Cancel = true; // Clear keeps the dialog open
            pad.Clear();
        };
        if (await ShowModalAsync(dialog) != ContentDialogResult.Primary || !pad.HasInk) return null;
        return new DrawnPad(pad.Strokes, SignaturePadView.StrokeWidth, remember.IsChecked == true);
    }

    /// <summary>
    /// The signature remembered on this PC, offered before a blank pad: <b>Use</b>
    /// places it as it is, <b>Draw new</b> opens the pad, <b>Delete</b> forgets it
    /// here (no confirmation). Shown on white, as the pad is — the ink is black.
    /// </summary>
    private async Task<SavedSignatureChoice> AskSavedSignatureAsync(byte[] png)
    {
        BitmapImage? picture = null;
        try { picture = await DecodeStampPreviewAsync(png); }
        catch (Exception) { /* a file that no longer decodes can still be deleted or replaced */ }

        var frame = new Border
        {
            Background = new SolidColorBrush(Colors.White), Height = 160, Padding = new Thickness(12),
            BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(4),
            BorderBrush = (Brush)Application.Current.Resources["ControlStrokeColorDefaultBrush"],
            Child = picture is null
                ? new TextBlock { Text = I18n.T("signature-offer-unshowable"), Foreground = new SolidColorBrush(Colors.Black), TextWrapping = TextWrapping.Wrap }
                : new Image { Source = picture, Stretch = Stretch.Uniform },
        };
        AutomationProperties.SetName(frame, I18n.T("signature-offer-preview"));
        AutomationProperties.SetAutomationId(frame, "SavedSignature");
        var delete = new Button { Content = I18n.T("signature-delete") };
        AutomationProperties.SetAutomationId(delete, "DeleteSavedSignature");
        var content = new StackPanel { Spacing = 8, MinWidth = 360 };
        content.Children.Add(frame);
        content.Children.Add(delete);
        var first = DialogDefaults.SavedSignatureFocus(canUse: picture is not null);
        var dialog = new ContentDialog
        {
            XamlRoot = Content.XamlRoot, Title = I18n.T("signature-offer-title"), Content = content,
            PrimaryButtonText = I18n.T("signature-use"), SecondaryButtonText = I18n.T("signature-draw-new"), CloseButtonText = I18n.T("signature-cancel"),
            // Use, or Draw new when there is no picture to use: never Delete, and never nothing.
            DefaultButton = first == DialogButton.Primary ? ContentDialogButton.Primary : ContentDialogButton.Secondary,
            IsPrimaryButtonEnabled = picture is not null,
        };
        // Delete is the first focusable control in the content, so WinUI would
        // focus it on open, and a focused button answers Enter itself: Enter
        // would forget the saved signature (GTK #738). Start on the default.
        // WinUI may place that initial focus after Opened has run, and the
        // template parts may not exist yet inside Opened, so the focus is also
        // turned away from Delete as it arrives from outside the dialog.
        dialog.Opened += (_, _) => FocusDialogButton(dialog, first);
        delete.GettingFocus += (_, args) =>
        {
            if (IsWithin(args.OldFocusedElement, dialog)) return; // Tab or a click inside the dialog
            if (DialogButtonPart(dialog, first) is { } target) args.TrySetNewFocusedElement(target);
        };
        var deleted = false;
        delete.Click += (_, _) =>
        {
            deleted = true;
            dialog.Hide();
        };
        var result = await ShowModalAsync(dialog);
        if (deleted) return SavedSignatureChoice.Delete;
        return result switch
        {
            ContentDialogResult.Primary => SavedSignatureChoice.Use,
            ContentDialogResult.Secondary => SavedSignatureChoice.DrawNew,
            _ => SavedSignatureChoice.Cancel,
        };
    }

    /// <summary>
    /// Puts the keyboard focus on one of <paramref name="dialog"/>'s own
    /// answer buttons, found by the template part names WinUI's ContentDialog
    /// style gives them. Leaves the focus alone if the template has none.
    /// </summary>
    private static void FocusDialogButton(ContentDialog dialog, DialogButton button) =>
        DialogButtonPart(dialog, button)?.Focus(FocusState.Keyboard);

    /// <summary>The template part showing <paramref name="button"/>, or null before the template is applied.</summary>
    private static Control? DialogButtonPart(ContentDialog dialog, DialogButton button)
    {
        var part = button switch
        {
            DialogButton.Primary => "PrimaryButton",
            DialogButton.Secondary => "SecondaryButton",
            DialogButton.Close => "CloseButton",
            _ => null,
        };
        return part is not null ? FindNamedDescendant(dialog, part) as Control : null;
    }

    private static bool IsWithin(DependencyObject? element, DependencyObject root)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (node == root) return true;
        }
        return false;
    }

    private static FrameworkElement? FindNamedDescendant(DependencyObject root, string name)
    {
        for (var index = 0; index < VisualTreeHelper.GetChildrenCount(root); index++)
        {
            var child = VisualTreeHelper.GetChild(root, index);
            if (child is FrameworkElement { Name: var found } element && found == name) return element;
            if (FindNamedDescendant(child, name) is { } deeper) return deeper;
        }
        return null;
    }
}
