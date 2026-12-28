using uniffi.pdf_ffi;

namespace Pdf.Windows.Facade;

internal sealed partial class GeneratedPdfCore
{
    private static FfiContentSelection Members(PdfCoreContentSelectionEdit edit) => new(
        [.. edit.Runs.Select(ContentRun)],
        [.. edit.Images.Select(image => new FfiContentImageItem(image.Id, image.PageIndex, Rect(image.Bbox), image.ResourceXObjectName))],
        [.. edit.Paths.Select(ContentPath)]);

    public PdfCoreRestackOutcome RestackContentSelection(IPdfCoreDocument document, PdfCoreContentSelectionEdit.Restack edit)
    {
        var to = edit.To switch
        {
            ContentRestack.Forward => FfiRestack.Forward,
            ContentRestack.Backward => FfiRestack.Backward,
            ContentRestack.ToFront => FfiRestack.ToFront,
            _ => FfiRestack.ToBack,
        };
        try
        {
            return PdfFfiMethods.RestackContentSelection(((GeneratedDocument)document).Handle, Members(edit), to) switch
            {
                FfiRestackOutcome.Done done => new(null, done.Runs, done.Images, done.Paths),
                FfiRestackOutcome.Refused refused => PdfCoreRestackOutcome.Refused(refused.Refusal switch
                {
                    FfiRestackRefusal.NothingAbove => ContentRestackRefusal.NothingAbove,
                    FfiRestackRefusal.NothingBelow => ContentRestackRefusal.NothingBelow,
                    FfiRestackRefusal.AlreadyFront => ContentRestackRefusal.AlreadyFront,
                    FfiRestackRefusal.AlreadyBack => ContentRestackRefusal.AlreadyBack,
                    FfiRestackRefusal.InForm => ContentRestackRefusal.InForm,
                    FfiRestackRefusal.MarkedContent => ContentRestackRefusal.MarkedContent,
                    FfiRestackRefusal.TextClip => ContentRestackRefusal.TextClip,
                    _ => ContentRestackRefusal.SpacingOperator,
                }),
                _ => throw new InvalidOperationException("Unknown restack outcome."),
            };
        }
        catch (FfiException.UnsupportedOperation refusal)
        {
            throw new PdfCoreException(PdfCoreError.UnsupportedOperation, nameof(FfiException.UnsupportedOperation), refusal.detail);
        }
        catch (FfiException error) { throw Translate(error); }
    }

    public void ApplyContentSelectionEdit(IPdfCoreDocument document, PdfCoreContentSelectionEdit edit)
    {
        var handle = ((GeneratedDocument)document).Handle;
        var selection = Members(edit);
        try
        {
            switch (edit)
            {
                case PdfCoreContentSelectionEdit.Move move:
                    PdfFfiMethods.MoveContentSelection(handle, selection, move.Dx, move.Dy);
                    break;
                case PdfCoreContentSelectionEdit.Place place:
                    PdfFfiMethods.PlaceContentSelection(handle, selection, [.. place.Boxes.Select(box => new FfiRect(box.X, box.Y, box.Width, box.Height))]);
                    break;
                case PdfCoreContentSelectionEdit.Remove:
                    PdfFfiMethods.RemoveContentSelection(handle, selection);
                    break;
                default:
                    throw new InvalidOperationException("Unsupported selection edit.");
            }
        }
        // Like a block refusal: the core's sentence is one the reader can act on.
        catch (FfiException.UnsupportedOperation refusal)
        {
            throw new PdfCoreException(PdfCoreError.UnsupportedOperation, nameof(FfiException.UnsupportedOperation), refusal.detail);
        }
        catch (FfiException error) { throw Translate(error); }
    }
}
