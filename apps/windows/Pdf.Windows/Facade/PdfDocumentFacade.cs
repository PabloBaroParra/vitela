using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

public sealed partial class PdfDocumentFacade : IDisposable
{
    private readonly IPdfCore _core;
    private readonly IDiagnosticLogger _diagnostics;
    private readonly bool _conservativeLifecycle;
    private readonly object _gate = new();
    private readonly SemaphoreSlim _documentChangeGate = new(1, 1);
    private SessionEntry? _currentSession;

    internal PdfDocumentFacade(IPdfCore core, IDiagnosticLogger diagnostics, bool conservativeLifecycle = false)
    {
        _core = core;
        _diagnostics = diagnostics;
        _conservativeLifecycle = conservativeLifecycle;
    }

    /// <summary>
    /// Opens a document, refusing while the current one holds unsaved
    /// annotation work. <paramref name="discardPendingEdits"/> is how the shell
    /// says the reader was asked and chose to lose it: the guard exists to make
    /// that loss deliberate, not to make it impossible.
    /// </summary>
    public async Task<OperationResult<DocumentSession>> OpenAsync(DocumentSource source, string? password = null, bool discardPendingEdits = false)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            lock (_gate)
            {
                if (!discardPendingEdits && _currentSession is { } current && HasLifecycleChanges(current))
                {
                    return OperationResult<DocumentSession>.Failure(CreateError(_conservativeLifecycle
                        ? I18n.T("open-unsaved-refusal-open")
                        : I18n.T("open-unsaved-refusal-open-annotations"), PdfCoreError.UnsavedChanges, "open", current.Id, null));
                }
            }

            var document = await Task.Run(() => _core.OpenFromBytes(source.Bytes, password)).ConfigureAwait(false);
            var session = new SessionEntry(Guid.NewGuid().ToString("N"), source.DisplayName, document, _core.ContentEditingAllowed(document), _core.PrintingAllowed(document), (ulong)source.Bytes.LongLength);
            lock (_gate)
            {
                RetireCurrentSessionLocked();
                _currentSession = session;
            }

            return OperationResult<DocumentSession>.Success(session.ToDto());
        }
        catch (PdfCoreException error)
        {
            return OperationResult<DocumentSession>.Failure(MapError(error, "open", null, null));
        }
        catch (Exception error)
        {
            return OperationResult<DocumentSession>.Failure(MapUnexpected(error, "open", null, null));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    public OperationResult<DocumentSession> OpenReadFailure(Exception error)
    {
        return OperationResult<DocumentSession>.Failure(MapUnexpected(error, "open", null, null));
    }

    public OperationResult<SavedDocument> SaveWriteFailure(Exception error)
    {
        return OperationResult<SavedDocument>.Failure(MapUnexpected(error, "save", null, null));
    }

    public async Task<OperationResult<DocumentSession>> CreateBlankAsync(bool discardPendingEdits = false)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            lock (_gate)
            {
                if (!discardPendingEdits && _currentSession is { } current && HasLifecycleChanges(current))
                {
                    return OperationResult<DocumentSession>.Failure(CreateError(_conservativeLifecycle
                        ? I18n.T("open-unsaved-refusal-create")
                        : I18n.T("open-unsaved-refusal-create-annotations"), PdfCoreError.UnsavedChanges, "create_blank", current.Id, null));
                }
            }

            var document = await Task.Run(_core.CreateBlank).ConfigureAwait(false);
            var session = new SessionEntry(Guid.NewGuid().ToString("N"), I18n.T("editor-untitled"), document, _core.ContentEditingAllowed(document), _core.PrintingAllowed(document));
            lock (_gate)
            {
                RetireCurrentSessionLocked();
                _currentSession = session;
            }

            return OperationResult<DocumentSession>.Success(session.ToDto());
        }
        catch (PdfCoreException error)
        {
            return OperationResult<DocumentSession>.Failure(MapError(error, "create_blank", null, null));
        }
        catch (Exception error)
        {
            return OperationResult<DocumentSession>.Failure(MapUnexpected(error, "create_blank", null, null));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    public Task<OperationResult<DocumentSession>> NavigateAsync(string sessionId, int delta)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(OperationResult<DocumentSession>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "navigate", sessionId, null)));
            }

            var target = (long)session.PageIndex + delta;
            if (target < 0 || target >= session.Document.PageCount)
            {
                return Task.FromResult(OperationResult<DocumentSession>.Success(session.ToDto()));
            }

            session.PageIndex = (uint)target;
            return Task.FromResult(OperationResult<DocumentSession>.Success(session.ToDto()));
        }
    }

    /// <summary>
    /// The session as the document describes it now — its page count and
    /// sizes included. The shell asks after an undo or redo, which can move,
    /// remove or restore pages behind its back.
    /// </summary>
    public Task<OperationResult<DocumentSession>> SessionAsync(string sessionId)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(OperationResult<DocumentSession>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "session", sessionId, null)));
            }

            session.ClampPageIndex();
            return Task.FromResult(OperationResult<DocumentSession>.Success(session.ToDto()));
        }
    }

    /// <summary>
    /// Inserts, rotates, removes or moves a page as one undoable step, rebuilds the
    /// preview, and hands back the session with its new page layout.
    /// </summary>
    /// <remarks>
    /// The preview rebuild is not optional: <see cref="RenderPageAsync"/> draws
    /// position <c>n</c> of the preview, and until it is rebuilt that is still
    /// the page that sat there before the edit.
    ///
    /// Removing the last page is refused here rather than left to the core,
    /// which would accept it: a document with no pages leaves the reader
    /// nothing to act on, not even a page to put back.
    /// </remarks>
    public async Task<OperationResult<DocumentSession>> EditPagesAsync(string sessionId, PageEdit edit)
    {
        const string operation = "page_edit";
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<DocumentSession>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, null));
                }

                if (edit is PageEdit.Remove && session.Document.PageCount <= 1)
                {
                    return OperationResult<DocumentSession>.Failure(CreateError("A document needs at least one page.", PdfCoreError.UnsupportedOperation, operation, sessionId, null));
                }

                try
                {
                    _core.ApplyEdit(session.Document, edit switch
                    {
                        PageEdit.Block block => ResolveBlockEdit(session, block),
                        PageEdit.OrganizePage page => ResolveOrganizePageEdit(session, page),
                        PageEdit.RotateAll all => ResolveRotateAll(session, all),
                        PageEdit.InsertBlank insert => new PdfCoreEdit.InsertBlankPage(insert.Index, insert.Orientation),
                        PageEdit.Rotate rotate => new PdfCoreEdit.RotatePage(rotate.PageIndex, rotate.DeltaDegrees),
                        PageEdit.Remove remove => new PdfCoreEdit.RemovePage(remove.PageIndex),
                        PageEdit.Move move => new PdfCoreEdit.MovePages(move.From, 1, move.To),
                        _ => throw new ArgumentOutOfRangeException(nameof(edit)),
                    });
                    session.EditRevision++;
                    // The PDF draws the page order and turn itself, so every
                    // later undo or redo owes the render side a rebuild too.
                    session.HasRecordedPreviewEdit = true;
                    session.ClampPageIndex();
                }
                catch (PdfCoreException error) when (error.Category == PdfCoreError.UnsupportedOperation)
                {
                    // Named: the generic "not supported" reads like a missing
                    // feature, when it is the document's own permissions — or
                    // an encryption that cannot survive the rewrite a
                    // reordering forces — that said no.
                    var message = edit is PageEdit.InsertBlank
                        ? I18n.T("organize-insert-blank-forbidden")
                        : I18n.T("organize-pages-forbidden");
                    return OperationResult<DocumentSession>.Failure(CreateError(message, error.Category, operation, sessionId, null));
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<DocumentSession>.Failure(MapError(error, operation, sessionId, null));
                }
            }

            var refreshed = await RefreshPreviewAsync(session, operation, null).ConfigureAwait(false);
            if (!refreshed.IsSuccess)
            {
                return OperationResult<DocumentSession>.Failure(refreshed.Error!);
            }

            lock (_gate)
            {
                return OperationResult<DocumentSession>.Success(session.ToDto());
            }
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    public Task<RenderResult> RenderCurrentPageAsync(string sessionId, uint dpi, bool invertContentColors)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(RenderResult.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "render", sessionId, null)));
            }

            return QueueRenderLocked(session, session.PageIndex, dpi, invertContentColors, hideAnnotations: false);
        }
    }

    public Task<RenderResult> RenderPageAsync(string sessionId, uint pageIndex, uint dpi, bool invertContentColors, bool hideAnnotations = false)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(RenderResult.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "render", sessionId, pageIndex)));
            }

            return QueueRenderLocked(session, pageIndex, dpi, invertContentColors, hideAnnotations);
        }
    }

    /// <summary>
    /// Renders every tile covering the viewport on one page, as a single core
    /// call.
    ///
    /// Tile batches run in their own lane, not the page's full-page render
    /// slot: the two describe different things about the same page, and making
    /// them supersede each other would mean a page could never hold both a
    /// coarse base bitmap and sharp tiles over it. A newer batch for the same
    /// page still discards the older one — a new batch means the viewport
    /// moved, so the old one is answering a question nobody is asking.
    /// </summary>
    public Task<TileBatchResult> RenderPageTilesAsync(string sessionId, uint pageIndex, uint dpi, IReadOnlyList<PageRegion> tiles, bool invertContentColors, bool hideAnnotations = false)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(TileBatchResult.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "render_tiles", sessionId, pageIndex)));
            }

            if (tiles.Count == 0)
            {
                return Task.FromResult(TileBatchResult.Success([]));
            }

            return QueueTileBatchLocked(session, pageIndex, dpi, tiles, invertContentColors, hideAnnotations);
        }
    }

    public Task<OperationResult<DocumentSession>> NavigateToSearchResultAsync(string sessionId, SearchHit hit)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(OperationResult<DocumentSession>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "navigate_search", sessionId, hit.PageIndex)));
            }

            if (hit.PageIndex >= session.Document.PageCount)
            {
                return Task.FromResult(OperationResult<DocumentSession>.Failure(CreateError(I18n.T("error-document-changed"), PdfCoreError.PageIndexOutOfBounds, "navigate_search", sessionId, hit.PageIndex)));
            }

            session.PageIndex = hit.PageIndex;
            return Task.FromResult(OperationResult<DocumentSession>.Success(session.ToDto()));
        }
    }

    public Task<OperationResult<AnnotationState>> AnnotationStateAsync(string sessionId)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "annotation_state", sessionId, null)));
            }

            return Task.FromResult(OperationResult<AnnotationState>.Success(session.AnnotationState(_core)));
        }
    }

    public Task<OperationResult<DocumentInfo>> DocumentInfoAsync(string sessionId)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(OperationResult<DocumentInfo>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "document_info", sessionId, null)));
            }

            try
            {
                return Task.FromResult(OperationResult<DocumentInfo>.Success(ToDocumentInfo(_core.ReadDocumentInfo(session.Document))));
            }
            catch (PdfCoreException error)
            {
                return Task.FromResult(OperationResult<DocumentInfo>.Failure(MapError(error, "document_info", sessionId, null)));
            }
        }
    }

    public Task<OperationResult<DocumentInfo>> SetDocumentInfoAsync(string sessionId, DocumentInfo info) =>
        MutateDocumentInfoAsync(sessionId, current => current with
        {
            Title = EmptyToNull(info.Title),
            Author = EmptyToNull(info.Author),
            Subject = EmptyToNull(info.Subject),
            Keywords = EmptyToNull(info.Keywords),
            Creator = EmptyToNull(info.Creator),
            Producer = EmptyToNull(info.Producer),
        });

    private static string? EmptyToNull(string? value) => string.IsNullOrEmpty(value) ? null : value;

    private static DocumentInfo ToDocumentInfo(PdfCoreDocumentInfo info) =>
        new(info.Title, info.Author, info.Subject, info.Keywords, info.Creator, info.Producer,
            info.CreationDate as MetadataDate, info.ModDate as MetadataDate);

    public Task<OperationResult<FormFieldState>> FormFieldsAsync(string sessionId)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(OperationResult<FormFieldState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "form_fields", sessionId, null)));
            }

            return Task.FromResult(OperationResult<FormFieldState>.Success(new FormFieldState(
                session.Id,
                [.. _core.ListFormFields(session.Document).Select(field => new FormField(field.Id, field.PageIndex, field.Name, field.Kind, field.Value, field.Style,
                    field.Rect is { } rect ? new AnnotationRect(rect.X, rect.Y, rect.Width, rect.Height) : null))],
                _core.AnnotationEditingAllowed(session.Document),
                _core.FormFieldEditingAllowed(session.Document))));
        }
    }

    /// <summary>
    /// Fills <paramref name="fieldId"/> in with <paramref name="value"/>, then
    /// rebuilds the preview so the page shows it.
    /// </summary>
    /// <remarks>
    /// Gated on the annotation permission, not content editing: ISO 32000-1
    /// table 22 bit 6 grants filling an existing field on its own, and the
    /// core's <c>apply_edit</c> draws the line in the same place. Reusing
    /// <see cref="SessionEntry.ContentEditingAllowed"/> would lock forms a
    /// document explicitly lets the reader fill.
    ///
    /// The refresh is what shows the value: pdfium paints a field from its
    /// <c>/AP</c>, which the core regenerates in the preview snapshot. The
    /// shell draws no overlay of its own, so there is nothing to paint twice.
    /// </remarks>
    public async Task<OperationResult<AnnotationState>> SetFormFieldValueAsync(string sessionId, ulong fieldId, FormFieldValue value)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        SessionEntry session;
        uint pageIndex;
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "form_fill", sessionId, null));
                }

                if (!_core.AnnotationEditingAllowed(session.Document))
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-fill-forbidden"), PdfCoreError.UnsupportedOperation, "form_fill", sessionId, null));
                }

                try
                {
                    var field = _core.ListFormFields(session.Document).FirstOrDefault(candidate => candidate.Id == fieldId);
                    if (field is null)
                    {
                        return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-changed"), PdfCoreError.FormFieldNotFound, "form_fill", sessionId, null));
                    }

                    pageIndex = field.PageIndex;
                    if (field.Value == value)
                    {
                        // Tabbing through a field without changing it must not
                        // leave an undo step, or a rebuild, behind.
                        return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                    }

                    _core.ApplyEdit(session.Document, new PdfCoreEdit.SetFieldValue(fieldId, value));
                    session.EditRevision++;
                    session.HasRecordedPreviewEdit = true;
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, "form_fill", sessionId, null));
                }
            }

            return await RefreshPreviewAsync(session, "form_fill", pageIndex).ConfigureAwait(false);
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>Moves a field without changing its dimensions; refuses an out-of-date row.</summary>
    public async Task<OperationResult<AnnotationState>> MoveFormFieldAsync(string sessionId, ulong fieldId, AnnotationRect expected, double x, double y)
    {
        const string operation = "form_move";
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            uint pageIndex;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, null));
                if (!_core.FormFieldEditingAllowed(session.Document))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-move-forbidden"), PdfCoreError.UnsupportedOperation, operation, sessionId, null));
                if (!double.IsFinite(x) || !double.IsFinite(y))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-position-invalid"), PdfCoreError.UnsupportedOperation, operation, sessionId, null));

                try
                {
                    var field = _core.ListFormFields(session.Document).FirstOrDefault(candidate => candidate.Id == fieldId);
                    if (field?.Rect is not { } rect || new AnnotationRect(rect.X, rect.Y, rect.Width, rect.Height) != expected)
                        return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-changed"), PdfCoreError.FormFieldNotFound, operation, sessionId, null));
                    if (rect.X == x && rect.Y == y) return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                    pageIndex = field.PageIndex;
                    _core.ApplyEdit(session.Document, new PdfCoreEdit.MoveFormField(fieldId, rect with { X = x, Y = y }));
                    session.EditRevision++;
                    session.HasRecordedPreviewEdit = true;
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, operation, sessionId, null));
                }
            }

            return await RefreshPreviewAsync(session, operation, pageIndex).ConfigureAwait(false);
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>Resizes a field without moving its origin; refuses an out-of-date row.</summary>
    public Task<OperationResult<AnnotationState>> ResizeFormFieldAsync(string sessionId, ulong fieldId, AnnotationRect expected, double width, double height)
        => ResizeFormFieldAsync(sessionId, fieldId, expected, expected with { Width = width, Height = height });

    /// <summary>Renames a field's definition, with the same structural permissions as field creation.</summary>
    public async Task<OperationResult<AnnotationState>> RenameFormFieldAsync(string sessionId, ulong fieldId, string expectedName, string name)
    {
        const string operation = "form_rename";
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            uint pageIndex;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, null));

                if (!_core.FormFieldEditingAllowed(session.Document))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-rename-forbidden"), PdfCoreError.UnsupportedOperation, operation, sessionId, null));

                try
                {
                    var field = _core.ListFormFields(session.Document).FirstOrDefault(candidate => candidate.Id == fieldId);
                    if (field is null || field.Name != expectedName)
                        return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-changed"), PdfCoreError.FormFieldNotFound, operation, sessionId, null));

                    if (field.Name == name) return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                    pageIndex = field.PageIndex;
                    _core.ApplyEdit(session.Document, new PdfCoreEdit.RenameFormField(fieldId, name));
                    session.EditRevision++;
                    session.HasRecordedPreviewEdit = true;
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, operation, sessionId, null));
                }
            }

            return await RefreshPreviewAsync(session, operation, pageIndex).ConfigureAwait(false);
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>Updates one field's font size while preserving its font and color.</summary>
    public Task<OperationResult<AnnotationState>> SetFormFieldFontSizeAsync(string sessionId, ulong fieldId, FormTextStyle expectedStyle, double sizePt)
        => RestyleFormFieldAsync(sessionId, fieldId, expectedStyle, expectedStyle with { SizePt = sizePt });

    /// <summary>Updates one field's font family while preserving its size and color.</summary>
    public Task<OperationResult<AnnotationState>> SetFormFieldFontAsync(string sessionId, ulong fieldId, FormTextStyle expectedStyle, FormFont font)
        => RestyleFormFieldAsync(sessionId, fieldId, expectedStyle, expectedStyle with { Font = font });

    /// <summary>Updates one field's text color while preserving its font and size.</summary>
    public Task<OperationResult<AnnotationState>> SetFormFieldColorAsync(string sessionId, ulong fieldId, FormTextStyle expectedStyle, AnnotationColor color)
        => RestyleFormFieldAsync(sessionId, fieldId, expectedStyle, expectedStyle with { Color = color });

    private async Task<OperationResult<AnnotationState>> RestyleFormFieldAsync(string sessionId, ulong fieldId, FormTextStyle expectedStyle, FormTextStyle style)
    {
        const string operation = "form_restyle";
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            uint pageIndex;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, null));
                if (!_core.FormFieldEditingAllowed(session.Document))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-style-forbidden"), PdfCoreError.UnsupportedOperation, operation, sessionId, null));
                if (!double.IsFinite(style.SizePt) || style.SizePt < 1 || style.SizePt > 72)
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-font-size-invalid"), PdfCoreError.UnsupportedOperation, operation, sessionId, null));
                if (!Enum.IsDefined(style.Font))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-font-unsupported"), PdfCoreError.UnsupportedOperation, operation, sessionId, null));

                try
                {
                    var field = _core.ListFormFields(session.Document).FirstOrDefault(candidate => candidate.Id == fieldId);
                    if (field?.Style is null || field.Style != expectedStyle)
                        return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-changed"), PdfCoreError.FormFieldNotFound, operation, sessionId, null));
                    if (field.Style == style) return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                    pageIndex = field.PageIndex;
                    _core.ApplyEdit(session.Document, new PdfCoreEdit.RestyleFormField(fieldId, style));
                    session.EditRevision++;
                    session.HasRecordedPreviewEdit = true;
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, operation, sessionId, null));
                }
            }

            return await RefreshPreviewAsync(session, operation, pageIndex).ConfigureAwait(false);
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>Places an undoable text field; creation requires the core's form-field editing permission.</summary>
    internal async Task<OperationResult<AnnotationState>> AddTextFieldAsync(string sessionId, uint pageIndex, PdfCoreRect rect)
        => await AddFormFieldAsync(sessionId, pageIndex, new PdfCoreEdit.AddTextField(pageIndex, rect)).ConfigureAwait(false);

    /// <summary>Places an undoable checkbox under the same creation permissions as a text field.</summary>
    internal async Task<OperationResult<AnnotationState>> AddCheckboxAsync(string sessionId, uint pageIndex, PdfCoreRect rect)
        => await AddFormFieldAsync(sessionId, pageIndex, new PdfCoreEdit.AddCheckbox(pageIndex, rect)).ConfigureAwait(false);

    /// <summary>Places an undoable two-option radio group using the core's shared layout.</summary>
    internal async Task<OperationResult<AnnotationState>> AddRadioGroupAsync(string sessionId, uint pageIndex, PdfCoreRect rect)
        => await AddFormFieldAsync(sessionId, pageIndex, new PdfCoreEdit.AddRadioGroup(pageIndex, rect)).ConfigureAwait(false);

    /// <summary>Places an undoable dropdown with the core's form-creation permission gate.</summary>
    internal async Task<OperationResult<AnnotationState>> AddDropdownAsync(string sessionId, uint pageIndex, PdfCoreRect rect)
        => await AddFormFieldAsync(sessionId, pageIndex, new PdfCoreEdit.AddDropdown(pageIndex, rect)).ConfigureAwait(false);

    private async Task<OperationResult<AnnotationState>> AddFormFieldAsync(string sessionId, uint pageIndex, PdfCoreEdit edit)
    {
        const string operation = "form_create";
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, pageIndex));
                }

                if (pageIndex >= session.Document.PageCount)
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-changed"), PdfCoreError.PageIndexOutOfBounds, operation, sessionId, pageIndex));
                }

                if (!_core.FormFieldEditingAllowed(session.Document))
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-create-forbidden"), PdfCoreError.UnsupportedOperation, operation, sessionId, pageIndex));
                }

                try
                {
                    _core.ApplyEdit(session.Document, edit);
                    session.EditRevision++;
                    session.HasRecordedPreviewEdit = true;
                }
                catch (PdfCoreException error) when (error.Category == PdfCoreError.UnsupportedOperation)
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("forms-create-forbidden"), error.Category, operation, sessionId, pageIndex));
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, operation, sessionId, pageIndex));
                }
            }

            return await RefreshPreviewAsync(session, operation, pageIndex).ConfigureAwait(false);
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    internal Task<OperationResult<AnnotationState>> EditAnnotationAsync(string sessionId, PdfCoreEdit edit) =>
        WriteAnnotationAsync(sessionId, document => { _core.ApplyEdit(document, edit); return true; });

    /// <summary>Sends an annotation elsewhere among the ones drawn on its page. A refusal is a successful answer: nothing was recorded.</summary>
    public async Task<OperationResult<AnnotationRestacked>> RestackAnnotationAsync(string sessionId, ulong annotationId, ContentRestack to)
    {
        AnnotationRestackRefusal? refusal = null;
        var result = await WriteAnnotationAsync(sessionId, document => (refusal = _core.RestackAnnotation(document, annotationId, to)) is null).ConfigureAwait(false);
        return result.IsSuccess
            ? OperationResult<AnnotationRestacked>.Success(new(refusal, refusal is null ? result.Value : null))
            : OperationResult<AnnotationRestacked>.Failure(result.Error!);
    }

    /// <summary>Runs one annotation edit; <paramref name="apply"/> answers whether it recorded anything.</summary>
    private async Task<OperationResult<AnnotationState>> WriteAnnotationAsync(string sessionId, Func<IPdfCoreDocument, bool> apply)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out var session))
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "annotation_edit", sessionId, null));
                }
                try
                {
                    if (apply(session.Document)) session.EditRevision++;
                    return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, "annotation_edit", sessionId, null));
                }
            }
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>
    /// Where a dropped or pasted image should land, anchored by its top-left
    /// corner at (<paramref name="anchorX"/>, <paramref name="anchorY"/>) in
    /// PDF space.
    ///
    /// Takes no session and no lock: <c>stamp_placement</c> reads the image
    /// bytes and nothing else, so it cannot observe or disturb a document. It
    /// exists so the shell never sizes a stamp itself — the image's own
    /// proportions decide, in the core, for every shell alike.
    /// </summary>
    internal OperationResult<PdfCoreRect> StampPlacement(byte[] imageBytes, double anchorX, double anchorY)
    {
        try
        {
            return OperationResult<PdfCoreRect>.Success(_core.StampPlacement(imageBytes, anchorX, anchorY));
        }
        catch (PdfCoreException error)
        {
            return OperationResult<PdfCoreRect>.Failure(MapError(error, "annotation_edit", null, null));
        }
    }

    /// <summary>
    /// Where a page-space rect lands on the page as drawn — turn, flip and
    /// zoom included. Every overlay the shell paints over a page goes through
    /// here (or <see cref="PlacePoint"/>), so that a page carrying
    /// <c>/Rotate</c> gets its overlays turned with it by the same code the
    /// GTK shell uses, rather than by per-turn arithmetic copied into C#.
    /// </summary>
    /// <remarks>
    /// No session and no error path: this is pure geometry over values the
    /// shell already holds, the same shape as <see cref="StampPlacement"/>.
    /// </remarks>
    public PlacedRect PlaceRect(AnnotationRect rect, PagePlacement page) => _core.PlaceRect(rect, page);

    /// <summary><see cref="PlaceRect"/> for a bare point — an ink vertex, a handle, an anchor.</summary>
    public PlacedPoint PlacePoint(AnnotationPoint point, PagePlacement page) => _core.PlacePoint(point, page);

    /// <summary>A pointer position on the drawn page, back into page space.</summary>
    public AnnotationPoint PointToPdf(PlacedPoint point, PagePlacement page) => _core.PointToPdf(point, page);

    /// <summary>
    /// Inserts a Stamp annotation — kept separate from <see cref="EditAnnotationAsync"/>
    /// because <c>insert_image_stamp</c> is its own FFI entrypoint (image bytes,
    /// not a <c>PdfCoreEdit</c> value), but otherwise follows the same
    /// gate-lock-apply-bump-revision shape.
    /// </summary>
    internal async Task<OperationResult<AnnotationState>> InsertStampAsync(string sessionId, uint pageIndex, byte[] imageBytes, PdfCoreRect rect)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out var session))
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "annotation_edit", sessionId, null));
                }
                try
                {
                    _core.InsertImageStamp(session.Document, pageIndex, imageBytes, rect);
                    session.EditRevision++;
                    return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, "annotation_edit", sessionId, pageIndex));
                }
            }
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }


    /// <summary>
    /// Parses one page's editable content — the text runs its content stream
    /// paints. Dispatched off the UI thread: this re-parses the page's stream
    /// every call, since the core deliberately never caches page content the
    /// way it caches annotations.
    /// </summary>
    /// <remarks>
    /// Refused outright on a document whose permissions withhold content
    /// editing, rather than read and then refused at the edit: offering a
    /// reader runs they are not allowed to change is worse than telling them
    /// once.
    /// </remarks>
    public async Task<OperationResult<PageContent>> PageContentAsync(string sessionId, uint pageIndex)
    {
        SessionEntry session;
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out session))
            {
                return OperationResult<PageContent>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "page_content", sessionId, pageIndex));
            }

            if (!session.ContentEditingAllowed)
            {
                return OperationResult<PageContent>.Failure(CreateError(I18n.T("refusal-content-forbidden"), PdfCoreError.UnsupportedOperation, "page_content", sessionId, pageIndex));
            }
        }

        try
        {
            // One dispatch for both: the fonts are only useful joined to the
            // runs that name them, and asking twice would parse the page's
            // resources on two different threads for one answer.
            var (content, fonts, paths, blocks, turns, groups) = await Task.Run(() =>
            {
                var content = _core.ReadPageContent(session.Document, pageIndex);
                return (content,
                    _core.PageFontFamilies(session.Document, pageIndex),
                    _core.ReadPagePaths(session.Document, pageIndex),
                    _core.ReadPageParagraphBlocks(session.Document, pageIndex),
                    content.Images.Count == 0 ? null : _core.ReadImageTurns(session.Document, pageIndex),
                    _core.ReadPageGroups(session.Document, pageIndex));
            }).ConfigureAwait(false);
            lock (_gate)
            {
                if (session.Retired || _currentSession != session)
                {
                    // The ids in this parse belong to bytes nobody is looking
                    // at any more; handing them back would let a later edit
                    // target the wrong document.
                    return OperationResult<PageContent>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "page_content", sessionId, pageIndex));
                }
            }

            ContentTextRun[] runs = [.. content.TextRuns.Select(run => new ContentTextRun(run, fonts.GetValueOrDefault(run.ResourceFontName)))];
            return OperationResult<PageContent>.Success(WithGroups(new PageContent(
                pageIndex,
                runs,
                [.. content.Images.Select(image => new ContentImage(image, sessionId, session.EditRevision, turns?.GetValueOrDefault(image.Id)))],
                [.. paths.Select(path => new ContentPath(path, sessionId, session.EditRevision))])
            {
                TextBlocks = TextBlocksOf(blocks, runs),
            }, groups));
        }
        catch (PdfCoreException error)
        {
            return OperationResult<PageContent>.Failure(MapError(error, "page_content", sessionId, pageIndex));
        }
        catch (Exception error)
        {
            return OperationResult<PageContent>.Failure(MapUnexpected(error, "page_content", sessionId, pageIndex));
        }
    }

    /// <summary>
    /// Retypes <paramref name="run"/> as <paramref name="text"/>, keeping the
    /// run's font, size and position, then rebuilds the preview so the page
    /// shows it.
    /// </summary>
    /// <remarks>
    /// The refresh is not optional and not the caller's to skip: retyped text
    /// is drawn by the PDF itself, so until the render side is re-derived the
    /// reader is looking at the old words with a status line claiming
    /// otherwise. It is also why this returns only after the refresh — the
    /// shell re-renders on the result.
    ///
    /// Retyping the same run twice folds into the first edit rather than
    /// queueing a second, which the core handles; the caller may simply send
    /// the run it read and the text it wants.
    /// </remarks>
    public async Task<OperationResult<AnnotationState>> ReplaceTextRunAsync(string sessionId, ContentTextRun run, string text)
        => await WriteTextRunAsync(sessionId, run, new PdfCoreEdit.ReplaceTextRun(run.Source, text)).ConfigureAwait(false);

    /// <summary>
    /// Retypes a composite-font run using the standard inserted-text font.
    /// The caller owns the explicit user confirmation because substitution may
    /// change the text's appearance.
    /// </summary>
    public async Task<OperationResult<AnnotationState>> ReplaceTextRunWithInsertedFontAsync(
        string sessionId,
        ContentTextRun run,
        string text)
        => await WriteTextRunAsync(
            sessionId,
            run,
            new PdfCoreEdit.ReplaceTextRunWithInsertedFont(run.Source, text)).ConfigureAwait(false);

    private async Task<OperationResult<AnnotationState>> WriteTextRunAsync(
        string sessionId,
        ContentTextRun run,
        PdfCoreEdit edit)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        SessionEntry session;
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "content_edit", sessionId, run.PageIndex));
                }

                try
                {
                    _core.ApplyEdit(session.Document, edit);
                    session.EditRevision++;
                    session.HasRecordedPreviewEdit = true;
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, "content_edit", sessionId, run.PageIndex));
                }
            }

            return await RefreshPreviewAsync(session, "content_edit", run.PageIndex).ConfigureAwait(false);
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>
    /// Rebuilds what rendering draws from the edits queued so far, off the UI
    /// thread — it saves a snapshot in memory and reopens it, which is real
    /// work on a large document.
    /// </summary>
    /// <remarks>
    /// A failure here is reported but never rolls the edit back. The command
    /// stays recorded and undoable, and if the failure is real rather than a
    /// stale session the eventual save hits the same error with the same
    /// explanation. Dropping an edit the reader already confirmed, to keep a
    /// preview honest, is the worse trade.
    /// </remarks>
    private async Task<OperationResult<AnnotationState>> RefreshPreviewAsync(SessionEntry session, string operation, uint? pageIndex)
    {
        try
        {
            // An empty Documents view has no preview to render. History or
            // insertion rebuilds it as soon as the model has pages again.
            if (session.Document.PageCount > 0)
                await Task.Run(() => _core.RefreshPreview(session.Document)).ConfigureAwait(false);
        }
        catch (PdfCoreException error)
        {
            return OperationResult<AnnotationState>.Failure(MapError(error, operation, session.Id, pageIndex));
        }
        catch (Exception error)
        {
            return OperationResult<AnnotationState>.Failure(MapUnexpected(error, operation, session.Id, pageIndex));
        }

        lock (_gate)
        {
            if (session.Retired || _currentSession != session)
            {
                return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, session.Id, pageIndex));
            }

            return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
        }
    }

    public Task<OperationResult<AnnotationState>> UndoAsync(string sessionId) => HistoryAsync(sessionId, undo: true);
    public Task<OperationResult<AnnotationState>> RedoAsync(string sessionId) => HistoryAsync(sessionId, undo: false);

    /// <summary>
    /// Whether saving this session would break a signature the document
    /// already carries — the question the shell asks so it can warn before
    /// the reader commits to a save.
    /// </summary>
    /// <remarks>
    /// Asking this and then saving is not a race worth guarding: more edits
    /// arriving in between can only move the answer from false to true, and a
    /// save that became signature-breaking without an acknowledgement is
    /// refused by the core anyway. The reader gets told either way; the only
    /// difference is whether they are told as a question or as a failure.
    /// </remarks>
    public async Task<OperationResult<bool>> WillInvalidateSignaturesAsync(string sessionId)
    {
        SessionEntry session;
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out session))
            {
                return OperationResult<bool>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "signatures", sessionId, null));
            }
        }

        try
        {
            // Off the UI thread: answering means scanning every object for a
            // signature dictionary, which on a large document is long enough
            // to be felt as a stutter.
            var invalidates = session.BaseBreaksSignatures || await Task.Run(() => _core.WillInvalidateSignatures(session.Document)).ConfigureAwait(false);
            return OperationResult<bool>.Success(invalidates);
        }
        catch (PdfCoreException error)
        {
            return OperationResult<bool>.Failure(MapError(error, "signatures", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<bool>.Failure(MapUnexpected(error, "signatures", sessionId, null));
        }
    }

    public async Task<OperationResult<bool>> ProtectionWillInvalidateSignaturesAsync(string sessionId)
    {
        SessionEntry session;
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out session))
            {
                return OperationResult<bool>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "protect_signatures", sessionId, null));
            }
        }

        try
        {
            return OperationResult<bool>.Success(session.BaseBreaksSignatures || await Task.Run(() => _core.ProtectionWillInvalidateSignatures(session.Document)).ConfigureAwait(false));
        }
        catch (PdfCoreException error)
        {
            return OperationResult<bool>.Failure(MapError(error, "protect_signatures", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<bool>.Failure(MapUnexpected(error, "protect_signatures", sessionId, null));
        }
    }

    /// <param name="signaturesAcknowledged">
    /// Pass <c>true</c> only after the reader has been told the save breaks an
    /// existing signature and chose to continue — see
    /// <see cref="WillInvalidateSignaturesAsync"/>. The default is <c>false</c>
    /// on purpose: a caller that has not thought about signatures gets a
    /// refusal, not a broken one.
    /// </param>
    public async Task<OperationResult<SavedDocument>> SaveToDestinationAsync(string sessionId, Func<byte[], Task> replaceDestination, bool signaturesAcknowledged = false)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        SessionEntry session;
        ulong revision;
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<SavedDocument>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "save", sessionId, null));
                }
                revision = session.EditRevision;
            }

            var bytes = await Task.Run(() => _core.SaveToBytes(session.Document, signaturesAcknowledged)).ConfigureAwait(false);
            await replaceDestination(bytes).ConfigureAwait(false);
            lock (_gate)
            {
                session.SavedRevision = revision;
                session.BaseIsFile = false;
                return OperationResult<SavedDocument>.Success(new SavedDocument(bytes, revision));
            }
        }
        catch (PdfCoreException error)
        {
            return OperationResult<SavedDocument>.Failure(MapError(error, "save", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<SavedDocument>.Failure(MapUnexpected(error, "save", sessionId, null));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    public async Task<OperationResult<byte[]>> ProtectToDestinationAsync(
        string sessionId,
        string openPassword,
        string permissionsPassword,
        Func<byte[], Task> replaceDestination,
        bool signaturesAcknowledged = false)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<byte[]>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "protect", sessionId, null));
                }
                if (!session.ContentEditingAllowed)
                {
                    return OperationResult<byte[]>.Failure(CreateError(I18n.T("protect-changes-forbidden"), PdfCoreError.UnsupportedOperation, "protect", sessionId, null));
                }
            }

            var bytes = await Task.Run(() => _core.ProtectToBytes(session.Document, openPassword, permissionsPassword, signaturesAcknowledged)).ConfigureAwait(false);
            await replaceDestination(bytes).ConfigureAwait(false);
            return OperationResult<byte[]>.Success(bytes);
        }
        catch (PdfCoreException error)
        {
            return OperationResult<byte[]>.Failure(MapError(error, "protect", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<byte[]>.Failure(MapUnexpected(error, "protect", sessionId, null));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>
    /// Why this session cannot be compressed, as a sentence the reader can be
    /// shown, or <c>null</c> when it can. There is no "compress anyway" for
    /// this gate: a document whose protection survives the save comes out
    /// encrypted, and encrypted bytes cannot be repacked.
    /// </summary>
    public async Task<OperationResult<string?>> CompressionRefusalAsync(string sessionId)
    {
        SessionEntry session;
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out session))
            {
                return OperationResult<string?>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "compress_refusal", sessionId, null));
            }
        }

        try
        {
            var refusal = await Task.Run(() => _core.CompressionRefusal(session.Document)).ConfigureAwait(false);
            return OperationResult<string?>.Success(refusal is null ? null : Sentence(refusal));
        }
        catch (PdfCoreException error)
        {
            return OperationResult<string?>.Failure(MapError(error, "compress_refusal", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<string?>.Failure(MapUnexpected(error, "compress_refusal", sessionId, null));
        }
    }

    /// <summary>
    /// The compression's own signature question — not
    /// <see cref="WillInvalidateSignaturesAsync"/>, which asks about a
    /// different save and answers <c>false</c> for a signed, unedited file.
    /// </summary>
    public async Task<OperationResult<bool>> CompressionWillInvalidateSignaturesAsync(string sessionId)
    {
        SessionEntry session;
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out session))
            {
                return OperationResult<bool>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "compress_signatures", sessionId, null));
            }
        }

        try
        {
            return OperationResult<bool>.Success(session.BaseBreaksSignatures || await Task.Run(() => _core.CompressedSaveWillInvalidateSignatures(session.Document)).ConfigureAwait(false));
        }
        catch (PdfCoreException error)
        {
            return OperationResult<bool>.Failure(MapError(error, "compress_signatures", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<bool>.Failure(MapUnexpected(error, "compress_signatures", sessionId, null));
        }
    }

    /// <summary>
    /// Compresses the session into bytes and hands them back with the report.
    /// </summary>
    /// <remarks>
    /// Unlike <see cref="SaveToDestinationAsync"/>, this takes no destination:
    /// whether there is a file worth writing is only known once it has run,
    /// so the caller reads <see cref="CompressionResult.Reduced"/> first. Nor
    /// does it touch <c>SavedRevision</c> — a smaller copy elsewhere is not
    /// this session saved, and its pending edits stay pending.
    /// </remarks>
    public async Task<OperationResult<CompressionResult>> CompressAsync(string sessionId, CompressionPreset preset, bool signaturesAcknowledged = false)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<CompressionResult>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "compress", sessionId, null));
                }
            }

            var corePreset = preset switch
            {
                CompressionPreset.Lossless => PdfCoreCompressPreset.Lossless,
                CompressionPreset.Balanced => PdfCoreCompressPreset.Balanced,
                CompressionPreset.Small => PdfCoreCompressPreset.Small,
                _ => throw new ArgumentOutOfRangeException(nameof(preset)),
            };
            var saved = await Task.Run(() => _core.SaveCompressedToBytes(session.Document, corePreset, signaturesAcknowledged)).ConfigureAwait(false);
            return OperationResult<CompressionResult>.Success(new CompressionResult(
                saved.Bytes, saved.BeforeBytes, saved.AfterBytes, saved.SavedBytes, saved.Reduced, saved.Refusals));
        }
        catch (PdfCoreException error)
        {
            return OperationResult<CompressionResult>.Failure(MapError(error, "compress", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<CompressionResult>.Failure(MapUnexpected(error, "compress", sessionId, null));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>The core's lower-case clause, capitalised and stopped.</summary>
    private static string Sentence(string clause) =>
        clause.Length == 0 ? clause : char.ToUpperInvariant(clause[0]) + clause[1..] + ".";

    public async Task<OperationResult<DocumentSession>> ReopenProtectedAsync(
        string sessionId,
        string displayName,
        byte[] bytes,
        string openPassword,
        string permissionsPassword)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        SessionEntry source;
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out source))
                {
                    return OperationResult<DocumentSession>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "reopen_protected", sessionId, null));
                }
            }

            var document = await Task.Run(() =>
            {
                var reopened = _core.OpenWithPasswordsFromBytes(bytes, openPassword, permissionsPassword);
                _core.CarryTrackedItems(source.Document, reopened);
                return reopened;
            }).ConfigureAwait(false);
            var session = new SessionEntry(Guid.NewGuid().ToString("N"), displayName, document, _core.ContentEditingAllowed(document), _core.PrintingAllowed(document), (ulong)bytes.LongLength);
            lock (_gate)
            {
                RetireCurrentSessionLocked();
                _currentSession = session;
                return OperationResult<DocumentSession>.Success(session.ToDto());
            }
        }
        catch (PdfCoreException error)
        {
            return OperationResult<DocumentSession>.Failure(MapError(error, "reopen_protected", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<DocumentSession>.Failure(MapUnexpected(error, "reopen_protected", sessionId, null));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    private async Task<OperationResult<AnnotationState>> HistoryAsync(string sessionId, bool undo)
    {
        var operation = undo ? "undo" : "redo";
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        SessionEntry session;
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, null));
                }
                try
                {
                    if (undo ? _core.Undo(session.Document) : _core.Redo(session.Document))
                    {
                        session.EditRevision++;
                    }
                    else
                    {
                        return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                    }
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, operation, sessionId, null));
                }

                if (!session.HasRecordedPreviewEdit)
                {
                    // Annotation-only history: the shell redraws its own
                    // overlays and the bitmap underneath never changed.
                    return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                }
            }

            // A session that has touched page content refreshes on every step,
            // without asking which command moved: the step that *removes* the
            // last content edit is exactly the one whose preview would
            // otherwise keep showing it.
            return await RefreshPreviewAsync(session, operation, null).ConfigureAwait(false);
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    public void Dispose()
    {
        lock (_gate)
        {
            RetireCurrentSessionLocked();
        }
    }

    /// <summary>
    /// Retires the current session under <see cref="_gate"/>: abandoned render
    /// requests complete as discarded (never left hanging), and the document is
    /// disposed only once no render call is in flight on another thread.
    /// </summary>
    private void RetireCurrentSessionLocked()
    {
        var session = _currentSession;
        _currentSession = null;
        if (session is null)
        {
            return;
        }

        session.Retired = true;
        session.AbandonPendingRenders();
        session.AbandonPendingSearches();
        if (session.HasNoInFlightOperations)
        {
            session.Dispose();
        }
    }

    private Task<SearchResult> QueueSearchLocked(SessionEntry session, string query)
    {
        var request = new SearchRequest(++session.Search.Sequence, query, new TaskCompletionSource<SearchResult>(TaskCreationOptions.RunContinuationsAsynchronously));
        session.Search.Pending?.Completion.TrySetResult(SearchResult.Discarded());
        session.Search.Pending = request;
        if (!session.Search.DispatchScheduled)
        {
            session.Search.DispatchScheduled = true;
            _ = DispatchSearchAsync(session);
        }

        return request.Completion.Task;
    }

    private async Task DispatchSearchAsync(SessionEntry session)
    {
        await Task.Yield();

        SearchRequest request;
        lock (_gate)
        {
            if (_currentSession != session || session.Search.Pending is null)
            {
                session.Search.Pending?.Completion.TrySetResult(SearchResult.Discarded());
                session.Search.Pending = null;
                session.Search.DispatchScheduled = false;
                return;
            }

            request = session.Search.Pending;
            session.Search.Pending = null;
            session.InFlightSearches++;
        }

        SearchResult result;
        try
        {
            var hits = await Task.Run(() => _core.Search(session.Document, request.Query)).ConfigureAwait(false);
            result = SearchResult.Success(new SearchResults(session.Id, request.Sequence, request.Query, [.. hits.Select(hit => new SearchHit(hit.PageIndex, hit.Text, [.. hit.CharacterBounds.Select(bounds => new SearchRect(bounds.XPt, bounds.YPt, bounds.WidthPt, bounds.HeightPt))]))]));
        }
        catch (PdfCoreException error)
        {
            result = SearchResult.Failure(MapError(error, "search", session.Id, null));
        }
        catch (Exception error)
        {
            result = SearchResult.Failure(MapUnexpected(error, "search", session.Id, null));
        }

        lock (_gate)
        {
            session.InFlightSearches--;
            if (session.Retired)
            {
                session.Search.DispatchScheduled = false;
                if (session.HasNoInFlightOperations)
                {
                    session.Dispose();
                }

                request.Completion.TrySetResult(SearchResult.Discarded());
                return;
            }

            var stillCurrent = _currentSession == session && session.Search.Sequence == request.Sequence;
            request.Completion.TrySetResult(stillCurrent ? result : SearchResult.Discarded());
            if (session.Search.Pending is not null)
            {
                _ = DispatchSearchAsync(session);
            }
            else
            {
                session.Search.DispatchScheduled = false;
            }
        }
    }

    private Task<RenderResult> QueueRenderLocked(SessionEntry session, uint pageIndex, uint dpi, bool invertContentColors, bool hideAnnotations)
    {
        var page = session.GetPage(pageIndex);
        var request = new RenderRequest(++page.Sequence, dpi, invertContentColors, hideAnnotations, new TaskCompletionSource<RenderResult>(TaskCreationOptions.RunContinuationsAsynchronously));
        page.Pending?.Completion.TrySetResult(RenderResult.Discarded());
        page.Pending = request;
        if (!page.DispatchScheduled)
        {
            page.DispatchScheduled = true;
            _ = DispatchRenderAsync(session, pageIndex, page);
        }

        return request.Completion.Task;
    }

    private async Task DispatchRenderAsync(SessionEntry session, uint pageIndex, PageRenderState page)
    {
        await Task.Yield();

        RenderRequest request;
        lock (_gate)
        {
            if (_currentSession != session || page.Pending is null)
            {
                page.Pending?.Completion.TrySetResult(RenderResult.Discarded());
                page.Pending = null;
                page.DispatchScheduled = false;
                return;
            }

            request = page.Pending;
            page.Pending = null;
            session.InFlightRenders++;
        }

        RenderResult result;
        try
        {
            var bitmap = await Task.Run(() => _core.RenderPage(session.Document, pageIndex, request.Dpi, request.InvertContentColors, request.HideAnnotations)).ConfigureAwait(false);
            result = RenderResult.Success(new RenderedPage(session.Id, pageIndex, request.Sequence, bitmap.Width, bitmap.Height, bitmap.Stride, bitmap.Rgba));
        }
        catch (PdfCoreException error) when (error.Category == PdfCoreError.DocumentNotFound && session.Document.PageCount == 0)
        {
            result = RenderResult.Empty();
        }
        catch (PdfCoreException error)
        {
            result = RenderResult.Failure(MapError(error, "render", session.Id, pageIndex));
        }
        catch (Exception error)
        {
            result = RenderResult.Failure(MapUnexpected(error, "render", session.Id, pageIndex));
        }

        lock (_gate)
        {
            session.InFlightRenders--;
            if (session.Retired)
            {
                // Dispose before completing so awaiting continuations observe
                // the retired document as already released.
                page.DispatchScheduled = false;
                if (session.HasNoInFlightOperations)
                {
                    session.Dispose();
                }

                request.Completion.TrySetResult(RenderResult.Discarded());
                return;
            }

            // Staleness is per page: a newer request for the SAME page (or a
            // session swap) discards this result. Rendering a page that is
            // not the "current" one is deliberate in a continuous viewer.
            var stillCurrent = _currentSession == session && page.Sequence == request.Sequence;
            request.Completion.TrySetResult(stillCurrent ? result : RenderResult.Discarded());

            if (page.Pending is not null)
            {
                _ = DispatchRenderAsync(session, pageIndex, page);
            }
            else
            {
                page.DispatchScheduled = false;
            }
        }
    }

    private Task<TileBatchResult> QueueTileBatchLocked(SessionEntry session, uint pageIndex, uint dpi, IReadOnlyList<PageRegion> tiles, bool invertContentColors, bool hideAnnotations)
    {
        var page = session.GetPage(pageIndex);
        var request = new TileBatchRequest(++page.TileSequence, dpi, invertContentColors, hideAnnotations, tiles, new TaskCompletionSource<TileBatchResult>(TaskCreationOptions.RunContinuationsAsynchronously));
        page.PendingTiles?.Completion.TrySetResult(TileBatchResult.Discarded());
        page.PendingTiles = request;
        if (!page.TileDispatchScheduled)
        {
            page.TileDispatchScheduled = true;
            _ = DispatchTileBatchAsync(session, pageIndex, page);
        }

        return request.Completion.Task;
    }

    private async Task DispatchTileBatchAsync(SessionEntry session, uint pageIndex, PageRenderState page)
    {
        await Task.Yield();

        TileBatchRequest request;
        lock (_gate)
        {
            if (_currentSession != session || page.PendingTiles is null)
            {
                page.PendingTiles?.Completion.TrySetResult(TileBatchResult.Discarded());
                page.PendingTiles = null;
                page.TileDispatchScheduled = false;
                return;
            }

            request = page.PendingTiles;
            page.PendingTiles = null;
            session.InFlightRenders++;
        }

        TileBatchResult result;
        try
        {
            var bitmaps = await Task.Run(() => _core.RenderPageTiles(session.Document, pageIndex, request.Dpi, request.Tiles, request.InvertContentColors, request.HideAnnotations)).ConfigureAwait(false);
            result = TileBatchResult.Success([.. bitmaps.Select(bitmap => new RenderedPage(session.Id, pageIndex, request.Sequence, bitmap.Width, bitmap.Height, bitmap.Stride, bitmap.Rgba))]);
        }
        catch (PdfCoreException error)
        {
            result = TileBatchResult.Failure(MapError(error, "render_tiles", session.Id, pageIndex));
        }
        catch (Exception error)
        {
            result = TileBatchResult.Failure(MapUnexpected(error, "render_tiles", session.Id, pageIndex));
        }

        lock (_gate)
        {
            session.InFlightRenders--;
            if (session.Retired)
            {
                page.TileDispatchScheduled = false;
                if (session.HasNoInFlightOperations)
                {
                    session.Dispose();
                }

                request.Completion.TrySetResult(TileBatchResult.Discarded());
                return;
            }

            var stillCurrent = _currentSession == session && page.TileSequence == request.Sequence;
            request.Completion.TrySetResult(stillCurrent ? result : TileBatchResult.Discarded());

            if (page.PendingTiles is not null)
            {
                _ = DispatchTileBatchAsync(session, pageIndex, page);
            }
            else
            {
                page.TileDispatchScheduled = false;
            }
        }
    }

    private bool TryGetCurrentSession(string sessionId, out SessionEntry session)
    {
        session = _currentSession!;
        return session is not null && session.Id == sessionId;
    }

    private UserSafeError MapError(PdfCoreException error, string operation, string? sessionId, uint? pageIndex)
    {
        var message = error.Category switch
        {
            PdfCoreError.PasswordRequired or PdfCoreError.WrongPassword => I18n.T("error-password-required"),
            PdfCoreError.UnsupportedSecurityHandler or PdfCoreError.UnsupportedOperation => I18n.T("error-unsupported"),
            PdfCoreError.InvalidImage => I18n.T("error-invalid-image"),
            // Named, and with the character in it: this is the one failure the
            // reader can clear themselves, by typing something else.
            PdfCoreError.EncodingGap => error.ReaderFacingDetail is { Length: > 0 } character
                ? I18n.T("error-font-gap", ("character", character))
                : I18n.T("error-font-gap-unknown"),
            // The core's own sentence about the range the reader typed.
            PdfCoreError.InvalidPageSelection => error.ReaderFacingDetail is { Length: > 0 } sentence
                ? sentence
                : I18n.T("error-page-selection"),
            PdfCoreError.InvalidSaveRequest => I18n.T("error-request-failed"),
            // Named rather than folded into the generic message: the user can
            // act on it (save a copy elsewhere, or keep the signed original),
            // and "could not be processed" would read like a bug in Vitela.
            PdfCoreError.SignaturesWouldBeInvalidated => I18n.T("error-signatures-invalidated"),
            PdfCoreError.PageIndexOutOfBounds or PdfCoreError.AnnotationNotFound or PdfCoreError.FormFieldNotFound or PdfCoreError.BitmapNotFound => I18n.T("error-document-changed"),
            _ => I18n.T("error-processing-failed")
        };
        return CreateError(message, error.Category, operation, sessionId, pageIndex);
    }

    private UserSafeError MapUnexpected(Exception error, string operation, string? sessionId, uint? pageIndex)
    {
        return CreateError(I18n.T("error-processing-failed"), PdfCoreError.Internal, operation, sessionId, pageIndex, error.GetType().Name);
    }

    private UserSafeError CreateError(string message, PdfCoreError category, string operation, string? sessionId, uint? pageIndex, string sanitizedDetail = "typed_failure")
    {
        var correlationId = Guid.NewGuid().ToString("N");
        _diagnostics.Failure(category, operation, correlationId, sessionId, pageIndex, sanitizedDetail);
        // Both categories mean "the document is encrypted and this password
        // (or its absence) did not unlock it" — the UI treats them the same:
        // prompt and retry. Everything else is a dead-end failure.
        var requiresPassword = category is PdfCoreError.PasswordRequired or PdfCoreError.WrongPassword;
        return new UserSafeError(message, correlationId, requiresPassword, category is PdfCoreError.UnsavedChanges);
    }

    private sealed class SessionEntry : IDisposable
    {
        private readonly Dictionary<uint, PageRenderState> _pages = [];

        public SessionEntry(string id, string displayName, IPdfCoreDocument document, bool contentEditingAllowed, bool printingAllowed, ulong? sourceByteCount = null)
        {
            Id = id;
            DisplayName = displayName;
            Document = document;
            ContentEditingAllowed = contentEditingAllowed;
            PrintingAllowed = printingAllowed;
            SourceByteCount = sourceByteCount;
        }

        public string Id { get; }
        public string DisplayName { get; }
        // Backing bytes, not a predicted uncompressed save size; unchanged by edits or copy output.
        public ulong? SourceByteCount { get; }
        public IPdfCoreDocument Document { get; }

        /// <summary>
        /// The reopened full save print renders from, when this session has
        /// annotations the preview leaves out. See <c>PreparePrintAsync</c>.
        /// </summary>
        public IPdfCoreDocument? PrintSnapshot { get; set; }

        /// <summary>Released snapshots a print render may still be reading. Closed once no print is in flight.</summary>
        public List<IPdfCoreDocument> ReleasedPrintSnapshots { get; } = [];

        /// <summary>The document a print render reads: the snapshot when there is one.</summary>
        public IPdfCoreDocument PrintDocument => PrintSnapshot ?? Document;

        /// <summary>
        /// The output snapshot an export renders from, when this session has
        /// annotations the preview leaves out. See <c>PrepareImageExportAsync</c>.
        /// Only touched behind the document gate, so no page export can still
        /// be reading it when it is closed.
        /// </summary>
        public IPdfCoreDocument? ExportSnapshot { get; set; }

        /// <summary>The document an exported page reads: the snapshot when there is one.</summary>
        public IPdfCoreDocument ExportDocument => ExportSnapshot ?? Document;
        public uint PageIndex { get; set; }
        public int InFlightRenders { get; set; }
        public int InFlightSearches { get; set; }
        public int InFlightPrints { get; set; }
        public bool Retired { get; set; }
        public ulong EditRevision { get; set; }
        /// <summary>The revision the document's file holds; <c>null</c> once something else was written over it.</summary>
        public ulong? SavedRevision { get; set; } = 0;

        /// <summary>
        /// Whether the bytes this session opened from had already broken a
        /// signature the original file carries — a recovered copy whose edits
        /// the core can no longer see. Every save-shaped signature question
        /// answers yes for it, so a Save still asks before overwriting the
        /// signed original.
        /// </summary>
        public bool BaseBreaksSignatures { get; init; }

        /// <summary>Whether the document's permissions allow rewriting page content.</summary>
        public bool ContentEditingAllowed { get; }

        /// <summary>Whether the document's permissions allow printing it (<c>/P</c> bit 3).</summary>
        public bool PrintingAllowed { get; }

        /// <summary>
        /// Whether this session has ever recorded an edit the PDF itself paints
        /// — retyped page text, or a filled-in form field, whose value pdfium
        /// draws from the widget's appearance — and so owes the render side a
        /// refresh after an undo or redo.
        ///
        /// Latched on rather than recounted: undoing the last such edit is
        /// exactly the moment the preview must be rebuilt to drop it, so an
        /// "are any pending right now" answer would skip the one refresh that
        /// matters most. Annotation-only sessions never set it and never pay
        /// for a refresh they would only have to undo.
        /// </summary>
        public bool HasRecordedPreviewEdit { get; set; }

        /// <summary>
        /// Whether replacing this document would throw away annotation work.
        ///
        /// Both halves are needed, and neither is enough alone. The revision
        /// counter only ever climbs — undo bumps it too, being an operation
        /// like any other — so on its own it could never return to clean and
        /// the reader had no way out but to save. The edit log's undo stack
        /// answers that half: emptied, there is nothing left to lose. But the
        /// stack alone would keep reporting work after a save, when the file
        /// on disk already holds every edit still sitting in it.
        ///
        /// This is the legacy facade policy. The shell uses
        /// <see cref="DiffersFromFile"/>.
        /// </summary>
        public bool HasUnsavedEdits(IPdfCore core) => EditRevision != SavedRevision && core.CanUndo(Document);

        /// <summary>
        /// Whether the bytes this session was opened from are what its file
        /// holds. Any write over that file ends it — the history survives a
        /// save, so undoing past one leaves the file ahead — and a restored copy
        /// never had it. A new document has no file and starts true as well: its
        /// blank page is all there is to lose.
        /// </summary>
        public bool BaseIsFile { get; set; } = true;

        /// <summary>
        /// Whether a save would change the file. With nothing left to undo the
        /// document is its base again, which counts as clean only while the base
        /// is the file. After a save, an edit and its undo stay unsaved: asking
        /// once too often is the safe direction.
        /// </summary>
        public bool DiffersFromFile(IPdfCore core) => EditRevision != SavedRevision && (!BaseIsFile || core.CanUndo(Document));
        public SearchState Search { get; } = new();
        public bool HasNoInFlightOperations => InFlightRenders == 0 && InFlightSearches == 0 && InFlightPrints == 0;

        public void AbandonPendingRenders()
        {
            foreach (var page in _pages.Values)
            {
                page.Pending?.Completion.TrySetResult(RenderResult.Discarded());
                page.Pending = null;
                page.PendingTiles?.Completion.TrySetResult(TileBatchResult.Discarded());
                page.PendingTiles = null;
            }
        }

        public void AbandonPendingSearches()
        {
            Search.Pending?.Completion.TrySetResult(SearchResult.Discarded());
            Search.Pending = null;
        }

        public PageRenderState GetPage(uint pageIndex)
        {
            if (!_pages.TryGetValue(pageIndex, out var state))
            {
                state = new PageRenderState();
                _pages.Add(pageIndex, state);
            }

            return state;
        }

        /// <summary>Keeps the current page on a page that still exists after a removal.</summary>
        public void ClampPageIndex()
        {
            var count = Document.PageCount;
            if (count > 0 && PageIndex >= count)
            {
                PageIndex = count - 1;
            }
        }

        public DocumentSession ToDto() => new(
            Id,
            DisplayName,
            Document.PageCount,
            PageIndex,
            Document.PageCount == 0 ? DocumentSessionState.Empty : DocumentSessionState.Ready,
            [.. Document.PageDimensions.Select(page => new PageDimensions(page.WidthPt, page.HeightPt, page.Rotation, page.OriginXPt, page.OriginYPt))],
            ContentEditingAllowed,
            PrintingAllowed,
            SourceByteCount,
            Document.PageIds);

        public AnnotationState AnnotationState(IPdfCore core) => new(
            Id,
            [.. core.Annotations(Document).Select(annotation => new Annotation(
                annotation.Id,
                annotation.PageIndex,
                (AnnotationKind)annotation.Kind,
                annotation.Rect is null ? null : new AnnotationRect(annotation.Rect.X, annotation.Rect.Y, annotation.Rect.Width, annotation.Rect.Height),
                annotation.Color is null ? null : new AnnotationColor(annotation.Color.R, annotation.Color.G, annotation.Color.B),
                [.. annotation.Points.Select(point => new AnnotationPoint(point.X, point.Y))],
                annotation.Contents,
                annotation.Layout,
                annotation.Style))],
            core.AnnotationEditingAllowed(Document),
            core.CanUndo(Document),
            core.CanRedo(Document))
        {
            Comments = core.Comments(Document),
            ContentBaseGeneration = core.ContentBaseGeneration(Document),
            ContentEditsCanCheckpoint = core.ContentEditsCanCheckpoint(Document),
        };

        /// <summary>Closes every released snapshot once no print render can still be reading one.</summary>
        public void DisposeReleasedPrintSnapshotsIfIdle()
        {
            if (InFlightPrints != 0)
            {
                return;
            }

            foreach (var snapshot in ReleasedPrintSnapshots)
            {
                snapshot.Dispose();
            }

            ReleasedPrintSnapshots.Clear();
        }

        public void Dispose()
        {
            PrintSnapshot?.Dispose();
            PrintSnapshot = null;
            foreach (var snapshot in ReleasedPrintSnapshots)
            {
                snapshot.Dispose();
            }

            ReleasedPrintSnapshots.Clear();
            ExportSnapshot?.Dispose();
            ExportSnapshot = null;
            Document.Dispose();
        }
    }

    private sealed class PageRenderState
    {
        public ulong Sequence { get; set; }
        public bool DispatchScheduled { get; set; }
        public RenderRequest? Pending { get; set; }
        /// <summary>Tile batches are sequenced apart from full-page renders — see <c>RenderPageTilesAsync</c>.</summary>
        public ulong TileSequence { get; set; }
        public bool TileDispatchScheduled { get; set; }
        public TileBatchRequest? PendingTiles { get; set; }
    }

    private sealed record RenderRequest(ulong Sequence, uint Dpi, bool InvertContentColors, bool HideAnnotations, TaskCompletionSource<RenderResult> Completion);

    private sealed record TileBatchRequest(ulong Sequence, uint Dpi, bool InvertContentColors, bool HideAnnotations, IReadOnlyList<PageRegion> Tiles, TaskCompletionSource<TileBatchResult> Completion);
    private sealed class SearchState
    {
        public ulong Sequence { get; set; }
        public bool DispatchScheduled { get; set; }
        public SearchRequest? Pending { get; set; }
    }

    private sealed record SearchRequest(ulong Sequence, string Query, TaskCompletionSource<SearchResult> Completion);
}
