package dev.vitela.pdf.viewer

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dev.vitela.pdf.R
import dev.vitela.pdf.core.AnnotationColor
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.CompressPreset
import dev.vitela.pdf.core.DocumentBlock
import dev.vitela.pdf.core.DocumentInfo
import dev.vitela.pdf.core.FieldTextStyle
import dev.vitela.pdf.core.FormFieldValue
import dev.vitela.pdf.core.PdfCore
import dev.vitela.pdf.core.PdfCoreError
import dev.vitela.pdf.core.PdfCoreResult
import dev.vitela.pdf.core.PdfDocument
import dev.vitela.pdf.core.RenderedPage
import dev.vitela.pdf.core.SaveSnapshot
import dev.vitela.pdf.core.SigningCertificate
import dev.vitela.pdf.core.TextStyleToggle
import dev.vitela.pdf.home.NoRecentStore
import dev.vitela.pdf.home.RecentDocument
import dev.vitela.pdf.home.RecentStore
import dev.vitela.pdf.recovery.Autosaving
import dev.vitela.pdf.recovery.NoRecoveryStore
import dev.vitela.pdf.recovery.RecoveryKey
import dev.vitela.pdf.recovery.RecoveryOffer
import dev.vitela.pdf.recovery.RecoveryOffering
import dev.vitela.pdf.recovery.RecoveryStore
import dev.vitela.pdf.text.UiText
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Owns the document's lifecycle — open, replace, password retry, search —
 * and is the one entry point the screen talks to. Each feature lives in its
 * own class over the shared [ViewerSession]; the methods below them only
 * forward, so the screen and the tests see a single ViewModel.
 *
 * [compute] runs the core's work and [io] the shell's file writes; the
 * defaults are the production ones, and tests pass their own scheduler.
 * [signatures] keeps the drawn signature the user asked to be remembered;
 * the default remembers nothing. [recents] keeps Home's Recent list, with
 * [encodePreview] making each card's first-page PNG and [clock] stamping when
 * it was opened; the default store remembers nothing. [recovery] keeps the
 * crash-recovery copies, with [elapsed], a monotonic clock, timing its
 * retries; the default keeps none.
 */
class ViewerViewModel(
    private val core: PdfCore?,
    compute: CoroutineDispatcher = Dispatchers.Default,
    io: CoroutineDispatcher = Dispatchers.IO,
    signatures: SignatureStore = NoSignatureStore,
    recents: RecentStore = NoRecentStore,
    encodePreview: (RenderedPage) -> ByteArray? = { it.toPng() },
    private val clock: () -> Long = System::currentTimeMillis,
    recovery: RecoveryStore = NoRecoveryStore,
    elapsed: () -> Long = { System.nanoTime() / 1_000_000 },
) : ViewModel() {
    private val session = ViewerSession({ viewModelScope }, ViewerState(status = availabilityMessage(core), canOpen = core != null), compute, io)
    private val _state = session.state
    val state: StateFlow<ViewerState> = _state.asStateFlow()
    private var sourceBytes: ByteArray? = null
    /** The save target of [sourceBytes], kept beside it so a password retry opens with it. */
    private var sourceTarget: String? = null
    private var sourceStartTool: DocumentStartTool? = null
    /** The Recent entry [sourceBytes] will become once opened, kept beside it for a password retry. */
    private var sourceRecent: String? = null
    /**
     * Whether the reader already agreed to discard unsaved changes to open
     * [sourceBytes]. An encrypted replacement fails its first open and asks
     * for a password while the unsaved document stays installed; without
     * this, the retry would ask to discard a second time (#283). Spent once
     * the replacement is installed or the password prompt is cancelled.
     */
    private var sourceDiscardConfirmed = false
    private var pendingReplacement: PendingReplacement? = null
    private var nextDocumentId = 1L

    private val reader = ViewerReader(session)
    private val selection = TextSelecting(session)
    private val pageLayout = PageLayout(session, reader, selection)
    // The lambda reads its features when an undo runs, long after they all exist.
    private val annotations: AnnotationEditing = AnnotationEditing(session, selection, pageLayout) {
        formFilling.reread(it)
        contentEditing.reread(it)
    }
    private val formFilling: FormFilling = FormFilling(session, annotations, pageLayout) { reader.isOnScreen(it) }
    private val contentEditing: ContentEditing = ContentEditing(session, annotations, pageLayout, selection)
    private val formAuthoring: FormAuthoring = FormAuthoring(session, annotations, pageLayout, formFilling, selection)
    private val organizing = PageOrganizing(session, annotations, pageLayout, selection)
    private val importing = PageImporting(core, session, annotations, pageLayout)
    private val metadata = MetadataEditing(session, annotations)
    private val watermarking = Watermarking(session, annotations, pageLayout)
    private val imageExporting = ImageExporting(session)
    private val pageExtracting = PageExtracting(session)
    private val pageSplitting = PageSplitting(session)
    private val compressing = Compressing(session)
    private val protecting = Protecting(session, ::reopenProtected)
    private val signatureDrawing = SignatureDrawing(session, signatures) { png ->
        // One mode claims a page tap at a time, as with any other tool.
        contentEditing.close()
        formAuthoring.disarm()
        annotations.selectImageStamp(png, SIGNATURE_STAMP_PROMPT, SIGNATURE_PLACED, signature = true)
    }
    private val signing = Signing(session, { bytes, password -> openSigningCertificate(bytes, password) }, ::reopenSigned)
    private val autosaving = Autosaving(session, recovery, clock, elapsed)
    private val recoveryOffering = RecoveryOffering(core, session, recovery, ::installRecovered)
    private val saving = DocumentSaving(session, autosaving::forget)
    private val recentRemembering = RecentRemembering(session, recents, encodePreview)

    /**
     * [saveTarget] is where **Save** may later write this document back to;
     * omit it for bytes with no writable origin, such as the packaged sample.
     * [recent] is the opaque key Home's Recent list will remember it under
     * once it opens; omit it for bytes the app could not reopen later.
     */
    fun open(displayName: String, bytes: ByteArray, password: String? = null, saveTarget: String? = null, startTool: DocumentStartTool? = null, recent: String? = null) {
        cancelClose()
        if (_state.value.isDirty && session.document != null) {
            pendingReplacement = PendingReplacement(displayName, bytes, password, saveTarget, startTool, recent)
            _state.value = _state.value.copy(pendingReplacementTitle = displayName)
            return
        }
        replaceDocument(displayName, bytes, password, saveTarget, startTool = startTool, recent = recent)
    }

    fun confirmReplacement() {
        val replacement = pendingReplacement ?: return
        pendingReplacement = null
        _state.value = _state.value.copy(pendingReplacementTitle = null)
        replaceDocument(replacement.displayName, replacement.bytes, replacement.password, replacement.saveTarget, discardUnsaved = true, startTool = replacement.startTool, recent = replacement.recent)
    }

    fun cancelReplacement() {
        pendingReplacement = null
        if (_state.value.pendingReplacementTitle != null) _state.value = _state.value.copy(pendingReplacementTitle = null)
    }

    fun closeDocument() = closeDocument(_state.value.documentId, discardRevision = null)

    fun confirmClose() {
        val request = _state.value.pendingClose ?: return
        closeDocument(request.documentId, request.revision)
    }

    fun cancelClose() {
        _state.value = _state.value.copy(pendingClose = null)
    }

    private fun closeDocument(documentId: Long, discardRevision: Long?) {
        viewModelScope.launch {
            session.documentLane.withLock {
                val current = _state.value
                if (current.documentId != documentId || !documentCloseEnabled(current)) return@withLock
                if (discardRevision != null && current.pendingClose != DocumentCloseRequest(documentId, discardRevision)) return@withLock
                val document = session.document ?: return@withLock
                if (current.isDirty && discardRevision != current.revision) {
                    _state.value = current.copy(pendingClose = DocumentCloseRequest(documentId, current.revision))
                    return@withLock
                }
                reader.retireRenders()
                reader.reset()
                selection.closeDrag()
                importing.abandon()
                // Detach before yielding: a final viewport callback must not
                // schedule a new native render while this handle is closing.
                session.document = null
                autosaving.forget()
                _state.value = current.copy(isLoading = true, pendingClose = null)
                withContext(NonCancellable + session.compute) { document.close() }
                sourceBytes = null
                sourceTarget = null
                sourceStartTool = null
                sourceRecent = null
                sourceDiscardConfirmed = false
                pendingReplacement = null
                _state.value = ViewerState(canOpen = core != null, status = UiText.Resource(R.string.status_open_select))
            }
        }
    }

    private fun replaceDocument(displayName: String, bytes: ByteArray, password: String?, saveTarget: String?, discardUnsaved: Boolean = false, startTool: DocumentStartTool? = null, recent: String? = null) {
        val availableCore = core ?: return
        // Retain the selected bytes and the shell's opaque save target while
        // the session is active. Passwords are never retained after this call.
        viewModelScope.launch {
            session.documentLane.withLock {
            // An edit may have acquired this lane after open() checked state.
            // Check again before replacing the document it just modified.
            if (!discardUnsaved && _state.value.isDirty && session.document != null) {
                pendingReplacement = PendingReplacement(displayName, bytes, password, saveTarget, startTool, recent)
                _state.value = _state.value.copy(pendingReplacementTitle = displayName)
                return@withLock
            }
            sourceBytes = bytes
            sourceTarget = saveTarget
            sourceStartTool = startTool
            sourceRecent = recent
            sourceDiscardConfirmed = discardUnsaved
            _state.value = _state.value.copy(title = displayName, isLoading = true, needsPassword = false, passwordMessage = null, status = UiText.Resource(R.string.status_open_busy))
            when (val result = withContext(session.compute) { availableCore.openFromBytes(bytes, password) }) {
                is PdfCoreResult.Success -> {
                    install(displayName, result.value, saveTarget, startTool)
                    // Opened with a password: its first page must not be written to disk as a preview.
                    if (recent != null) rememberRecent(recent, displayName, result.value, preview = password == null)
                }
                is PdfCoreResult.Failure -> handleOpenFailure(result.error)
            }
            }
        }
    }

    /**
     * Makes [document] the open one. Called with the document lane held.
     * [takeOver] marks a recovered one: it opens unsaved, and hands over the
     * entry that protects it.
     */
    private suspend fun install(displayName: String, document: PdfDocument, saveTarget: String?, startTool: DocumentStartTool? = null, takeOver: (() -> RecoveryKey)? = null) {
        sourceDiscardConfirmed = false
        sourceStartTool = null
        importing.abandon()
        session.document?.close()
        session.document = document
        selection.closeDrag()
        reader.reset()
        val pageCount = document.pageCount
        // A fresh state, not a copy: the previous document's pages,
        // search hits and password flags must not survive. canOpen
        // is true by construction — reaching here proves the core
        // is present.
        _state.value = ViewerState(
            title = displayName,
            pageCount = pageCount,
            pageSizes = withContext(session.compute) { document.pageSizes },
            // Scroll back to the top: the list may still be parked
            // deep inside the document that was just replaced.
            scrollTarget = if (pageCount > 0) 0 else null,
            status = visibleRangeStatus(0, 0, pageCount),
            canPrint = pageCount > 0,
            canOpen = true,
            documentId = nextDocumentId++,
            startTool = startTool,
            // Published only on success: a failed open leaves the
            // previous document in place, and its target with it.
            saveTarget = saveTarget,
            isDirty = takeOver != null,
        )
        autosaving.documentInstalled(displayName, takeOver?.invoke())
        annotations.refresh(document)
        reader.showFirstWindow(pageCount)
        if (pageCount > 0) when (startTool) {
            DocumentStartTool.EditText -> openContentEdit()
            DocumentStartTool.Highlight -> setAnnotationTool(AnnotationTool.Highlight)
            // The reader opens on the Sign tab, where a signature is drawn; the certificate dialog is one of its tiles.
            DocumentStartTool.Sign -> Unit
            DocumentStartTool.Organize -> openOrganize()
            DocumentStartTool.Compress -> openCompress()
            null -> Unit
        }
    }

    /**
     * A recovered document has nowhere to write back to: its file may have
     * changed since, and **Save** would overwrite it without asking. It is not
     * a Recent entry either.
     */
    private suspend fun installRecovered(displayName: String, document: PdfDocument, takeOver: () -> RecoveryKey) {
        sourceBytes = null
        sourceTarget = null
        sourceRecent = null
        install(displayName, document, saveTarget = null, takeOver = takeOver)
    }

    /** Puts the document just installed first on Home's Recent list. Called with the document lane held. */
    private suspend fun rememberRecent(recent: String, displayName: String, document: PdfDocument, preview: Boolean) {
        sourceRecent = null
        val pageCount = document.pageCount
        val firstPage = if (preview && pageCount > 0) {
            val dpi = thumbnailDpi(_state.value.pageSizes.firstOrNull(), RECENT_PREVIEW_PX)
            withContext(session.compute) { (document.renderPage(0, dpi) as? PdfCoreResult.Success)?.value }
        } else {
            null
        }
        recentRemembering.remember(RecentDocument(recent, displayName, clock(), pageCount), firstPage)
    }

    /**
     * Protect's reopen: the file just written, opened under both passwords.
     * No dirty check — the protected bytes carry every pending edit — and the
     * passwords are not retained: [sourceBytes] only ever feeds a retry with
     * the single password the prompt asks for.
     */
    private suspend fun reopenProtected(displayName: String, bytes: ByteArray, openPassword: String, permissionsPassword: String, saveTarget: String?): PdfCoreError? {
        val availableCore = core ?: return PdfCoreError.Failed(R.string.error_core_not_packaged)
        return when (val result = withContext(session.compute) { availableCore.openWithPasswords(bytes, openPassword, permissionsPassword) }) {
            is PdfCoreResult.Failure -> result.error
            is PdfCoreResult.Success -> {
                sourceBytes = bytes
                sourceTarget = saveTarget
                sourceRecent = null
                install(displayName, result.value, saveTarget)
                null
            }
        }
    }

    private fun openSigningCertificate(bytes: ByteArray, password: String): PdfCoreResult<SigningCertificate> =
        core?.openSigningCertificate(bytes, password) ?: PdfCoreResult.Failure(PdfCoreError.Failed(R.string.error_core_not_packaged))

    /**
     * Sign's reopen: the file just written. No dirty check — signing refused
     * unsaved changes. An encrypted file comes back asking for its password,
     * which is never retained here: the prompt retries against these bytes.
     */
    private suspend fun reopenSigned(displayName: String, bytes: ByteArray, saveTarget: String?): PdfCoreError? {
        val availableCore = core ?: return PdfCoreError.Failed(R.string.error_core_not_packaged)
        return when (val result = withContext(session.compute) { availableCore.openFromBytes(bytes, null) }) {
            is PdfCoreResult.Success -> {
                sourceBytes = bytes
                sourceTarget = saveTarget
                sourceRecent = null
                install(displayName, result.value, saveTarget)
                null
            }
            is PdfCoreResult.Failure -> {
                if (result.error is PdfCoreError.PasswordRequired) {
                    sourceBytes = bytes
                    sourceTarget = saveTarget
                    sourceRecent = null
                    _state.value = _state.value.copy(title = displayName, needsPassword = true, passwordMessage = null)
                }
                result.error
            }
        }
    }

    fun retryPassword(password: String) {
        val bytes = sourceBytes ?: return
        replaceDocument(_state.value.title, bytes, password, sourceTarget, discardUnsaved = sourceDiscardConfirmed, startTool = sourceStartTool, recent = sourceRecent)
    }

    /**
     * Dismisses the password prompt without retrying. Without this, an
     * encrypted PDF whose password is unknown had no way out of the prompt
     * (T-085): [sourceBytes] is dropped so a stray retry cannot fire once the
     * user has given up on it.
     */
    fun cancelPassword() {
        if (!_state.value.needsPassword) return
        sourceBytes = null
        sourceTarget = null
        sourceStartTool = null
        sourceRecent = null
        sourceDiscardConfirmed = false
        _state.value = _state.value.copy(
            isLoading = false,
            needsPassword = false,
            passwordMessage = null,
            status = UiText.Resource(R.string.status_open_password_cancelled),
        )
    }

    fun reportReadFailure() {
        _state.value = _state.value.copy(status = UiText.Resource(R.string.status_open_unreadable))
    }

    // Home's Recent list
    val recentDocuments: StateFlow<List<RecentDocument>> get() = recentRemembering.entries
    fun loadRecents() = recentRemembering.load()
    fun removeRecent(uri: String) = recentRemembering.remove(uri)
    suspend fun recentThumbnail(uri: String): ByteArray? = recentRemembering.thumbnail(uri)

    /** A Recent card whose document could not be read: its file is gone, or its provider is unreachable. */
    fun reportRecentUnavailable(displayName: String, removed: Boolean) {
        _state.value = _state.value.copy(
            status = if (removed) UiText.Resource(R.string.status_open_recent_removed, displayName) else UiText.Resource(R.string.status_open_recent_failed, displayName),
        )
    }

    fun search(query: String) {
        val openDocument = session.document ?: return
        viewModelScope.launch {
            session.documentLane.withLock {
                if (session.document !== openDocument) return@withLock
                _state.value = _state.value.copy(searchQuery = query, status = UiText.Resource(R.string.status_search_busy))
                when (val result = withContext(session.compute) { openDocument.search(query) }) {
                    is PdfCoreResult.Success -> {
                        val hit = result.value.firstOrNull()
                        _state.value = _state.value.copy(
                            searchHits = result.value,
                            searchIndex = 0,
                            scrollTarget = hit?.pageIndex,
                            status = if (result.value.isEmpty()) UiText.Resource(R.string.status_search_none) else UiText.Resource(R.string.status_search_match, 1, result.value.size),
                        )
                    }
                    is PdfCoreResult.Failure -> _state.value = _state.value.copy(status = userMessage(result.error))
                }
            }
        }
    }

    fun stepSearch(delta: Int) {
        val hits = _state.value.searchHits
        val index = nextSearchIndex(_state.value.searchIndex, hits.size, delta)
        val hit = hits.getOrNull(index) ?: return
        _state.value = _state.value.copy(searchIndex = index, scrollTarget = hit.pageIndex, status = UiText.Resource(R.string.status_search_match, index + 1, hits.size))
    }

    // Reader
    fun onReaderPositionChanged(position: ReaderPosition) = reader.onPositionChanged(position)
    fun consumeScrollTarget() = reader.consumeScrollTarget()
    fun navigate(delta: Int) = reader.navigate(delta)
    fun goToPage(pageIndex: Int) = reader.goTo(pageIndex)
    fun zoomIn() = reader.zoomIn()
    fun zoomOut() = reader.zoomOut()
    fun setZoom(zoomFactor: Double, live: Boolean = false) = reader.setZoom(zoomFactor, live)
    fun fitWidth() = reader.fitWidth()
    fun fitPage() = reader.fitPage()

    // Save, share and print
    /** A throwaway copy to rasterize for printing; the caller closes it. See [DocumentSaving.printDocument]. */
    suspend fun printDocument(): PdfDocument? = saving.printDocument()
    suspend fun saveSnapshot(): SaveSnapshot? = saving.saveSnapshot()
    fun confirmSaved(snapshot: SaveSnapshot) = saving.confirmSaved(snapshot)
    fun reportSaveFailure() = saving.reportSaveFailure()
    suspend fun inPlaceSave(): InPlaceSave? = saving.inPlaceSave()
    fun reportInPlaceSaveFailure(save: InPlaceSave) = saving.reportInPlaceSaveFailure(save)
    /** The bytes and name **Share** sends; the session stays unsaved. See [DocumentSaving.shareBytes]. */
    suspend fun shareBytes(documentId: Long): SharedDocument? = saving.shareBytes(documentId)
    fun reportShareFailure(shared: SharedDocument) = saving.reportShareFailure(shared)
    fun reportShareUnavailable(shared: SharedDocument) = saving.reportShareUnavailable(shared)

    // Autosave and crash recovery
    /** Starts the autosave timer; only the app does, never a test that drains its scheduler. */
    fun startAutosave() = autosaving.start()
    /** The app left the screen. */
    fun snapshotForRecovery() = autosaving.snapshotNow()
    val recoveryOffer: StateFlow<RecoveryOffer?> get() = recoveryOffering.offer
    fun offerRecovery() = recoveryOffering.look()
    fun restoreRecovery() = recoveryOffering.restore()
    fun discardRecovery() = recoveryOffering.discard()
    fun keepRecoveryForLater() = recoveryOffering.keepForLater()

    // Document properties
    fun openMetadata() = metadata.open()
    fun editMetadata(draft: DocumentInfo) = metadata.edit(draft)
    fun dismissMetadata() = metadata.dismiss()
    fun applyMetadata() = metadata.apply()

    // Add watermark
    fun openWatermark() = watermarking.open()
    fun editWatermark(draft: WatermarkDraft) = watermarking.edit(draft)
    fun chooseWatermarkPicture(bytes: ByteArray) = watermarking.choosePicture(bytes)
    fun watermarkPictureUnreadable() = watermarking.pictureUnreadable()
    fun dismissWatermark() = watermarking.dismiss()
    fun applyWatermark() = watermarking.apply()

    // Export images
    fun openImageExport() = imageExporting.open()
    fun editImageExport(draft: ImageExportDraft) = imageExporting.edit(draft)
    fun dismissImageExport() = imageExporting.dismiss()
    suspend fun planImageExport(): Boolean = imageExporting.plan()
    fun cancelImageExport() = imageExporting.cancel()
    suspend fun exportImages(write: ImageFileWriter) = imageExporting.export(write)

    // Extract pages
    fun openPageExtract() = pageExtracting.open()
    fun editPageExtract(range: String) = pageExtracting.edit(range)
    fun dismissPageExtract() = pageExtracting.dismiss()
    /** The name to suggest in the save picker once the range is accepted, or null when it was refused. */
    suspend fun planPageExtract(): String? = pageExtracting.plan()
    fun cancelPageExtract() = pageExtracting.cancel()
    suspend fun extractPages(write: ExtractedPdfWriter) = pageExtracting.extract(write)

    // Split into several PDFs
    fun openPageSplit() = pageSplitting.open()
    fun editPageSplit(cuts: String) = pageSplitting.edit(cuts)
    fun dismissPageSplit() = pageSplitting.dismiss()
    /** True once the cuts are accepted and a folder should be asked for; false leaves the dialog open with the reason. */
    suspend fun planPageSplit(): Boolean = pageSplitting.plan()
    fun cancelPageSplit() = pageSplitting.cancel()
    suspend fun splitPages(write: SplitPartWriter) = pageSplitting.split(write)

    // Compress
    fun openCompress() = compressing.open()
    fun selectCompressPreset(preset: CompressPreset) = compressing.select(preset)
    fun dismissCompress() = compressing.dismiss()
    /** The name to suggest in the save picker once smaller bytes exist, or null when there is nothing to write. */
    suspend fun compress(): String? = compressing.compress()
    fun cancelCompress() = compressing.cancel()
    suspend fun writeCompressed(write: CompressedPdfWriter) = compressing.write(write)

    // Protect with a password
    fun openProtect() = protecting.open()
    fun dismissProtect() = protecting.dismiss()
    /** The name to suggest in the save picker once the passwords are accepted, or null when the dialog stays open. */
    fun confirmProtect(openPassword: String, permissionsPassword: String): String? = protecting.confirm(openPassword, permissionsPassword)
    fun cancelProtect() = protecting.cancel()
    suspend fun writeProtected(displayName: String, saveTarget: String?, write: ProtectedPdfWriter) = protecting.write(displayName, saveTarget, write)

    // Sign
    fun openSign() = signing.open()
    fun chooseSigningCertificate(name: String, bytes: ByteArray) = signing.chooseCertificate(name, bytes)
    fun unlockSigningCertificate(password: String) = signing.unlock(password)
    fun selectSigningIdentity(id: String) = signing.selectIdentity(id)
    fun dismissSign() = signing.dismiss()
    /** The name to suggest in the save picker once an identity is accepted, or null when there is nothing to sign with. */
    fun confirmSign(): String? = signing.confirm()
    fun cancelSign() = signing.cancel()
    suspend fun writeSigned(displayName: String, saveTarget: String?, write: SignedPdfWriter) = signing.write(displayName, saveTarget, write)

    // Organize pages
    fun openOrganize() = organizing.open()
    fun closeOrganize() {
        importing.abandon()
        organizing.close()
    }
    /** Moves the page at [index] one step toward the front ([delta] -1) or back (+1). */
    fun organizeMove(index: Int, delta: Int) = organizing.move(index, delta)
    /** Turns the page at [index] a quarter: [delta] is 90 or -90. */
    fun organizeRotate(index: Int, delta: Int) = organizing.rotate(index, delta)
    fun organizeDelete(index: Int) = organizing.delete(index)
    fun organizeInsertBlank(index: Int, landscape: Boolean) = organizing.insertBlank(index, landscape)
    /** The grid scrolled the card at [index] into view without a picture. */
    fun organizeThumbnail(index: Int) = organizing.requestThumbnail(index)

    fun organizeShow(view: OrganizeView) = organizing.show(view)

    fun organizeMoveBlock(block: DocumentBlock, delta: Int) = organizing.moveBlock(block, delta)

    fun organizeRotateBlock(block: DocumentBlock, delta: Int) = organizing.rotateBlock(block, delta)

    fun organizeDeleteBlock(block: DocumentBlock) = organizing.deleteBlock(block)

    fun importPdfs(sources: List<ImportSource>) = importing.start(sources)
    fun retryImportPassword(password: String) = importing.retryWithPassword(password)
    fun cancelImportPassword() = importing.cancelPassword()
    fun acceptImportWarnings() = importing.acceptWarnings()
    fun dismissImportWarnings() = importing.dismissWarnings()

    // Form fields
    fun openFormFields() = formFilling.open()
    fun closeFormFields() = formFilling.close()
    /** Fills a field in; [documentId] is the document the row was built for, so a late commit cannot reach another. */
    fun fillFormField(documentId: Long, fieldId: Long, value: FormFieldValue) = formFilling.fill(documentId, fieldId, value)
    /** Arms what the next page tap does to the form — place a field, or move one — or disarms with null. */
    fun armFormField(tap: FormFieldTap?) = formAuthoring.arm(tap)
    fun tapFormField(pageIndex: Int, point: AnnotationPoint) = formAuthoring.tap(pageIndex, point)
    /** A corner of the field armed for a move, dragged: [to] is the box it left. */
    fun resizeFormFieldTo(documentId: Long, fieldId: Long, to: AnnotationRect) = formAuthoring.resizeTo(documentId, fieldId, to)
    /** A row of the panel took focus. */
    fun focusFormField(documentId: Long, fieldId: Long) = formFilling.focus(documentId, fieldId)
    fun consumeFormFieldFocusRequest() = formFilling.consumeFocusRequest()
    /** Resizes a field in points, keeping its top-left corner; [documentId] is the document the row was built for. */
    fun resizeFormField(documentId: Long, fieldId: Long, width: Double, height: Double) = formAuthoring.resize(documentId, fieldId, width, height)
    /** Deletes a field and its widgets; [documentId] is the document the row was built for. */
    fun deleteFormField(documentId: Long, fieldId: Long) = formAuthoring.remove(documentId, fieldId)
    /** Renames a field; [documentId] is the document the row was built for. */
    fun renameFormField(documentId: Long, fieldId: Long, name: String) = formAuthoring.rename(documentId, fieldId, name)
    /** Sets a field's font, size and text color; [documentId] is the document the row was built for. */
    fun restyleFormField(documentId: Long, fieldId: Long, style: FieldTextStyle) = formAuthoring.restyle(documentId, fieldId, style)

    // Edit content
    fun openContentEdit() {
        formAuthoring.disarm()
        contentEditing.open()
    }
    fun closeContentEdit() = contentEditing.close()
    /** The reader laid out page [pageIndex] while the mode is armed. */
    fun contentPageShown(pageIndex: Int) = contentEditing.pageShown(pageIndex)
    fun tapContent(pageIndex: Int, point: AnnotationPoint, reach: Double) = contentEditing.tap(pageIndex, point, reach)
    /** A drag of the picked image or shape's body ([DragMode.Move]) or a corner handle, from [from] to [to] in PDF points: one undo step. */
    fun dragContent(pageIndex: Int, mode: DragMode, from: AnnotationPoint, to: AnnotationPoint) = contentEditing.dragPicked(pageIndex, mode, from, to)
    /** **Edit…** on the picked image or shape: its dialog, for exact sizes, replace, delete and the rest. */
    fun editPickedContent() = contentEditing.editPicked()
    /** Retypes the open editor's text block; [documentId] is the document the dialog was built for. */
    fun retypeTextBlock(documentId: Long, text: String) = contentEditing.text.retype(documentId, text)
    /** Deletes the open dialog's text block; [documentId] is the document the dialog was built for. */
    fun deleteTextBlock(documentId: Long) = contentEditing.text.deleteText(documentId)
    fun dismissTextBlockEditor() = contentEditing.text.dismissEditor()
    /** Swaps the retype dialog for an armed move of its block; [documentId] is the document the dialog was built for. */
    fun armTextMove(documentId: Long) = contentEditing.text.armMove(documentId)
    /** Presses Bold, Italic or Underline for the open dialog's block, keeping [typed]; [documentId] is the document the dialog was built for. */
    fun toggleEditorTextStyle(documentId: Long, style: TextStyleToggle, typed: String) = contentEditing.styles.toggleInEditor(documentId, style, typed)
    /** Presses Bold, Italic or Underline for every text block of the selection, one undo step. */
    fun toggleSelectionTextStyle(style: TextStyleToggle) = contentEditing.styles.toggleSelection(style)
    /** Resizes the open resizer's image to the typed size, in points; [documentId] is the document the dialog was built for. */
    fun resizeImage(documentId: Long, width: String, height: String) = contentEditing.images.resize(documentId, width, height)
    fun dismissImageResizer() = contentEditing.images.dismissResizer()
    /** Swaps the resize dialog for an armed move of its image; [documentId] is the document the dialog was built for. */
    fun armImageMove(documentId: Long) = contentEditing.images.armMove(documentId)
    /** Reshapes the open dialog's path to the typed size, in points; [documentId] is the document the dialog was built for. */
    fun resizePath(documentId: Long, width: String, height: String) = contentEditing.paths.resize(documentId, width, height)
    fun dismissPathShaper() = contentEditing.paths.dismissShaper()
    /** Swaps the shape dialog for an armed move of its path; [documentId] is the document the dialog was built for. */
    fun armPathMove(documentId: Long) = contentEditing.paths.armMove(documentId)
    /** Deletes the open dialog's path; [documentId] is the document the dialog was built for. */
    fun deletePath(documentId: Long) = contentEditing.paths.delete(documentId)
    /** Disarms a move of a run, an image or a path. */
    fun cancelContentMove() = contentEditing.cancelMove()
    /** A long-press and drag on page [pageIndex]: selects everything whose box touches [area], in PDF points. */
    fun marqueeContent(pageIndex: Int, area: AnnotationRect) = contentEditing.selections.marquee(pageIndex, area)
    /** A long-press that did not move: selects the item at [point], [reach] points of slack included. */
    fun pressContent(pageIndex: Int, point: AnnotationPoint, reach: Double) = contentEditing.selections.press(pageIndex, point, reach)
    /** Moves the selection by ([dx], [dy]) points as one undo step. */
    fun moveContentSelection(pageIndex: Int, dx: Double, dy: Double) = contentEditing.selections.move(pageIndex, dx, dy)
    fun deleteContentSelection() = contentEditing.selections.delete()
    fun clearContentSelection() {
        contentEditing.selections.clear()
        contentEditing.unpick()
    }
    /** Copies the selection into the clip held for Paste content. */
    fun copyContentSelection() = contentEditing.clipboard.copy()
    /** Copies the selection into the clip and deletes it, one undo step. */
    fun cutContentSelection() = contentEditing.clipboard.cut()
    /** Arms the next page tap to paste the held clip; nothing while none is held. */
    fun armContentPaste() = contentEditing.clipboard.armPaste()
    /** Deletes the open dialog's image; [documentId] is the document the dialog was built for. */
    fun deleteImage(documentId: Long) = contentEditing.images.delete(documentId)
    /** Checks the open dialog's image can be replaced; true means open the picker. [documentId] is the document the dialog was built for. */
    suspend fun prepareImageReplacement(documentId: Long): Boolean = contentEditing.images.prepareReplace(documentId)
    /** Replaces the prepared image's picture with the picked file's [bytes]. */
    fun replaceImage(bytes: ByteArray) = contentEditing.images.replace(bytes)
    /** The picker was dismissed or its file unreadable; [status] says which. */
    fun cancelImageReplacement(status: UiText) = contentEditing.images.cancelReplace(status)
    /** Arms the next page tap to place a new line of text. */
    fun armTextInsert() = contentEditing.inserts.armText()
    /** Arms the next page tap to place the chosen image [bytes]. */
    fun armImageInsert(bytes: ByteArray) = contentEditing.inserts.armImage(bytes)
    fun cancelInsert() = contentEditing.inserts.cancel()
    /** Inserts the open dialog's line as typed; [documentId] is the document the dialog was built for. */
    fun insertText(documentId: Long, text: String, size: String) = contentEditing.inserts.insertText(documentId, text, size)
    fun dismissTextInserter() = contentEditing.inserts.dismissInserter()

    // Annotations
    /** One mode claims a page tap at a time: choosing a tool leaves Edit text and disarms the form. */
    fun setAnnotationTool(tool: AnnotationTool) {
        contentEditing.close()
        formAuthoring.disarm()
        annotations.setTool(tool)
    }
    /** Puts the armed annotation tool down, leaving Edit content and the form panel as they are. */
    fun disarmAnnotationTool() = annotations.disarm()
    fun selectAnnotation(pageIndex: Int, point: AnnotationPoint) = annotations.select(pageIndex, point)
    /**
     * A tap or a drag on a page while no mode claims it. With the Form fields
     * panel open, a tap on a field is the field's — filled or focused — before
     * an annotation under it is selected. A tap that did nothing there — no
     * annotation selected, no text selection let go of, nothing armed —
     * toggles full-screen reading instead.
     */
    fun handlePageGesture(pageIndex: Int, origin: AnnotationPoint, current: AnnotationPoint, points: List<AnnotationPoint>, handleReach: Double) {
        val before = _state.value
        if (origin == current && before.activeAnnotationTool == AnnotationTool.Pointer && formFilling.tapPage(pageIndex, origin)) return
        val consumed = annotations.handlePageGesture(pageIndex, origin, current, points, handleReach)
        if (origin == current && chromeToggleOnTap(before, consumed, readTab)) setImmersive(!before.immersive)
    }

    /** Whether the Read tab is the one shown: the screen keeps the tab, and only its page taps toggle full screen. */
    private var readTab = true
    fun setReadTab(on: Boolean) { readTab = on }

    /** Hides the reader's chrome and the system bars, or brings them back; never over the page grid. */
    fun setImmersive(on: Boolean) {
        val current = _state.value
        if (on && !immersiveAvailable(current)) return
        if (current.immersive != on) _state.value = current.copy(immersive = on)
    }
    fun placeAnnotation(pageIndex: Int, origin: AnnotationPoint, current: AnnotationPoint, points: List<AnnotationPoint> = emptyList()) =
        annotations.place(pageIndex, origin, current, points)
    fun addNote(documentId: Long, text: String) = annotations.addNote(documentId, text)
    fun cancelNote() = annotations.cancelNote()
    fun openFreeTextEditor() = annotations.openFreeTextEditor()
    fun confirmFreeText(documentId: Long, text: String) = annotations.confirmFreeText(documentId, text)
    fun cancelFreeText() = annotations.cancelFreeText()
    fun readNote() = annotations.readNote()
    fun readComment(comment: dev.vitela.pdf.core.PdfComment) = annotations.readComment(comment)
    fun closeNoteReading() = annotations.closeNoteReading()
    fun selectImageStamp(bytes: ByteArray) = annotations.selectImageStamp(bytes)
    fun pasteImageStamp(bytes: ByteArray) = annotations.selectImageStamp(bytes, PASTE_STAMP_PROMPT)
    fun refusePaste(reason: UiText = CLIPBOARD_HAS_NO_IMAGE) {
        _state.value = _state.value.copy(status = reason)
    }

    /** A file dropped from another app (T-092): an image on a page stamps there. */
    fun dropImageStamp(pageIndex: Int, point: AnnotationPoint, bytes: ByteArray) = annotations.dropImageStamp(pageIndex, point, bytes)
    fun refuseDrop(reason: UiText) {
        _state.value = _state.value.copy(status = reason)
    }

    /** **Draw signature** (T-088): the remembered signature, or the pad — only where a stamp could be placed. */
    fun openSignaturePad() = signatureDrawing.open()
    fun closeSignaturePad() = signatureDrawing.closePad()
    fun useDrawnSignature(documentId: Long, png: ByteArray?, remember: Boolean = false) = signatureDrawing.useDrawn(documentId, png, remember)
    fun useSavedSignature(documentId: Long) = signatureDrawing.useSaved(documentId)
    fun drawNewSignature() = signatureDrawing.drawNew()
    fun deleteSavedSignature() = signatureDrawing.deleteSaved()
    fun closeSignatureChoice() = signatureDrawing.closeChoice()
    fun moveSelected(origin: AnnotationPoint, current: AnnotationPoint) = annotations.moveSelected(origin, current)
    fun resizeSelected(corner: HandleCorner, point: AnnotationPoint) = annotations.resizeSelected(corner, point)
    fun growSelected() = annotations.growSelected()
    fun openAnnotationResizer() = annotations.openResizer()
    fun resizeAnnotation(documentId: Long, width: String, height: String) = annotations.resize(documentId, width, height)
    fun cancelAnnotationResizer() = annotations.cancelResizer()
    fun openAnnotationPositioner() = annotations.openPositioner()
    fun positionAnnotation(documentId: Long, x: String, y: String) = annotations.position(documentId, x, y)
    fun cancelAnnotationPositioner() = annotations.cancelPositioner()
    fun restyleSelected(color: AnnotationColor) = annotations.restyleSelected(color)
    fun deleteSelected() = annotations.deleteSelected()
    fun stepAnnotation(forward: Boolean) = annotations.step(forward)
    fun consumeAnnotationReveal() = annotations.consumeReveal()
    fun undoAnnotations() = annotations.undo()
    fun redoAnnotations() = annotations.redo()

    // Text selection
    fun beginTextSelection(pageIndex: Int, point: AnnotationPoint) = selection.begin(pageIndex, point)
    fun extendTextSelection(point: AnnotationPoint) = selection.extend(point)
    fun endTextSelection() = selection.end()
    fun grabSelectionHandle(handle: SelectionHandle, point: AnnotationPoint) = selection.grab(handle, point)
    fun selectWordAt(pageIndex: Int, point: AnnotationPoint) = selection.selectWord(pageIndex, point)
    fun clearTextSelection() = selection.clear()

    /** Lets go of whatever is selected on the page — text, an annotation, page content — without editing anything. */
    fun clearSelection() {
        selection.clear()
        annotations.deselect()
        clearContentSelection()
    }

    private fun handleOpenFailure(error: PdfCoreError) {
        if (error !is PdfCoreError.PasswordRequired && error !is PdfCoreError.WrongPassword) sourceStartTool = null
        _state.value = _state.value.copy(isLoading = false, needsPassword = error is PdfCoreError.PasswordRequired || error is PdfCoreError.WrongPassword, passwordMessage = if (error is PdfCoreError.WrongPassword) UiText.Resource(R.string.status_open_password_wrong) else null, status = userMessage(error))
    }

    override fun onCleared() {
        selection.closeDrag()
        importing.abandon()
        // No decision about unsaved work was made, so its entry stays.
        autosaving.close(session.document)
        session.document = null
        recoveryOffering.close()
        super.onCleared()
    }

    private data class PendingReplacement(val displayName: String, val bytes: ByteArray, val password: String?, val saveTarget: String?, val startTool: DocumentStartTool?, val recent: String?)
}

private fun availabilityMessage(core: PdfCore?): UiText = if (core == null) UiText.Resource(R.string.status_open_unavailable) else UiText.Resource(R.string.status_open_select)
