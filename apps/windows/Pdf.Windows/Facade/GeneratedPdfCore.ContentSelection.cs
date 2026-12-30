using uniffi.pdf_ffi;

namespace Pdf.Windows.Facade;

internal sealed partial class GeneratedPdfCore
{
    private static FfiContentSelection Members(PdfCoreContentSelectionEdit edit) => new(
        [.. edit.Runs.Select(ContentRun)],
        [.. edit.Images.Select(image => new FfiContentImageItem(image.Id, image.PageIndex, Rect(image.Bbox), image.ResourceXObjectName))],
        [.. edit.Paths.Select(ContentPath)]);

    private static FfiRestack Way(ContentRestack to) => to switch
    {
        ContentRestack.Forward => FfiRestack.Forward,
        ContentRestack.Backward => FfiRestack.Backward,
        ContentRestack.ToFront => FfiRestack.ToFront,
        _ => FfiRestack.ToBack,
    };

    public AnnotationRestackRefusal? RestackAnnotation(IPdfCoreDocument document, ulong annotationId, ContentRestack to)
    {
        try
        {
            return PdfFfiMethods.RestackAnnotation(((GeneratedDocument)document).Handle, annotationId, Way(to)) switch
            {
                null => null,
                FfiAnnotationRestackRefusal.NotFound => AnnotationRestackRefusal.NotFound,
                FfiAnnotationRestackRefusal.FromFile => AnnotationRestackRefusal.FromFile,
                FfiAnnotationRestackRefusal.NotPainted => AnnotationRestackRefusal.NotPainted,
                FfiAnnotationRestackRefusal.Locked => AnnotationRestackRefusal.Locked,
                FfiAnnotationRestackRefusal.NothingAbove => AnnotationRestackRefusal.NothingAbove,
                FfiAnnotationRestackRefusal.NothingBelow => AnnotationRestackRefusal.NothingBelow,
                FfiAnnotationRestackRefusal.AlreadyFront => AnnotationRestackRefusal.AlreadyFront,
                _ => AnnotationRestackRefusal.AlreadyBack,
            };
        }
        catch (FfiException error) { throw Translate(error); }
    }

    public PdfCoreContentOutcome<ContentRestackRefusal> RestackContentSelection(IPdfCoreDocument document, PdfCoreContentSelectionEdit.Restack edit)
    {
        try
        {
            return PdfFfiMethods.RestackContentSelection(((GeneratedDocument)document).Handle, Members(edit), Way(edit.To)) switch
            {
                FfiRestackOutcome.Done done => new(null, done.Runs, done.Images, done.Paths),
                FfiRestackOutcome.Refused refused => PdfCoreContentOutcome<ContentRestackRefusal>.Refused(refused.Refusal switch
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

    public PdfCoreContentOutcome<ContentTransformRefusal> TransformContentSelection(IPdfCoreDocument document, PdfCoreContentSelectionEdit.Transform edit)
    {
        FfiContentTransform change = edit.Change.Kind switch
        {
            ContentTransformKind.MirrorHorizontally => new FfiContentTransform.MirrorHorizontally(),
            ContentTransformKind.MirrorVertically => new FfiContentTransform.MirrorVertically(),
            _ => new FfiContentTransform.Turn(edit.Change.Degrees),
        };
        try
        {
            return PdfFfiMethods.TransformContentSelection(((GeneratedDocument)document).Handle, Members(edit), change) switch
            {
                FfiTransformOutcome.Done done => new(null, [], done.Images, done.Paths),
                FfiTransformOutcome.Refused refused => PdfCoreContentOutcome<ContentTransformRefusal>.Refused(refused.Refusal switch
                {
                    FfiTransformRefusal.Text => ContentTransformRefusal.Text,
                    FfiTransformRefusal.DrawnAgain => ContentTransformRefusal.DrawnAgain,
                    FfiTransformRefusal.Collapses => ContentTransformRefusal.Collapses,
                    _ => ContentTransformRefusal.Unmeasured,
                }),
                _ => throw new InvalidOperationException("Unknown transform outcome."),
            };
        }
        catch (FfiException.UnsupportedOperation refusal)
        {
            throw new PdfCoreException(PdfCoreError.UnsupportedOperation, nameof(FfiException.UnsupportedOperation), refusal.detail);
        }
        catch (FfiException error) { throw Translate(error); }
    }

    public void GroupContentSelection(IPdfCoreDocument document, PdfCoreContentSelectionEdit.Group edit)
    {
        var handle = ((GeneratedDocument)document).Handle;
        try
        {
            if (edit.Together) PdfFfiMethods.GroupContentSelection(handle, Members(edit));
            else PdfFfiMethods.UngroupContentSelection(handle, Members(edit));
        }
        catch (FfiException.UnsupportedOperation refusal)
        {
            throw new PdfCoreException(PdfCoreError.UnsupportedOperation, nameof(FfiException.UnsupportedOperation), refusal.detail);
        }
        catch (FfiException error) { throw Translate(error); }
    }

    public IReadOnlyList<PdfCoreContentGroup> ReadPageGroups(IPdfCoreDocument document, uint pageIndex)
    {
        try
        {
            return [.. PdfFfiMethods.ReadPageGroups(((GeneratedDocument)document).Handle, pageIndex)
                .Select(group => new PdfCoreContentGroup(group.Runs, group.Images, group.Paths))];
        }
        catch (FfiException error) { throw Translate(error); }
    }

    public void CarryTrackedItems(IPdfCoreDocument from, IPdfCoreDocument to) =>
        PdfFfiMethods.CarryTrackedItems(((GeneratedDocument)from).Handle, ((GeneratedDocument)to).Handle);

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
