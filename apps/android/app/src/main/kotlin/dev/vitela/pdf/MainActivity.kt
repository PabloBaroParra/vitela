package dev.vitela.pdf

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.print.PrintManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.IntentCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.viewmodel.compose.viewModel
import dev.vitela.pdf.core.PdfCoreProvider
import dev.vitela.pdf.document.SafDocuments
import dev.vitela.pdf.document.SafExport
import dev.vitela.pdf.document.openablePdfUri
import dev.vitela.pdf.home.RecentActions
import dev.vitela.pdf.print.PdfPrintDocumentAdapter
import dev.vitela.pdf.recovery.RecoveryDialog
import dev.vitela.pdf.recovery.recoveryOfferVisible
import dev.vitela.pdf.sample.SampleDocument
import dev.vitela.pdf.ui.theme.VitelaTheme
import dev.vitela.pdf.viewer.CERTIFICATE_MIME_TYPES
import dev.vitela.pdf.viewer.CLIPBOARD_IMAGE_UNREADABLE
import dev.vitela.pdf.viewer.ContentEditActions
import dev.vitela.pdf.viewer.DocumentStartTool
import dev.vitela.pdf.viewer.DrawnSignatureActions
import dev.vitela.pdf.viewer.FormFieldActions
import dev.vitela.pdf.viewer.IMAGE_REPLACE_CANCELLED
import dev.vitela.pdf.viewer.IMAGE_UNREADABLE
import dev.vitela.pdf.viewer.ImportSource
import dev.vitela.pdf.viewer.OrganizeActions
import dev.vitela.pdf.viewer.SignActions
import dev.vitela.pdf.viewer.ViewerScreen
import dev.vitela.pdf.viewer.pastableImageUri
import dev.vitela.pdf.viewer.showsHome
import dev.vitela.pdf.viewer.SavedSignatureActions
import dev.vitela.pdf.viewer.signaturePng
import dev.vitela.pdf.viewer.ViewerViewModel
import dev.vitela.pdf.viewer.WatermarkActions
import dev.vitela.pdf.viewer.ZoomActions
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // Only a fresh launch opens what it was handed: a recreation (rotation) already has it open.
        val incoming = if (savedInstanceState == null) incomingPdf(intent) else null
        setContent { VitelaTheme { VitelaApp(incoming) } }
    }

    private fun incomingPdf(intent: Intent): Uri? {
        // The activity is exported: a malformed extra from another app must not crash the launch.
        val stream = runCatching { IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java) }.getOrNull()
        return openablePdfUri(intent.action, intent.data?.toString(), stream?.toString())?.let(Uri::parse)
    }
}

@Composable
private fun VitelaApp(
    incoming: Uri?,
    viewModel: ViewerViewModel = viewModel(factory = ViewerViewModelFactory(PdfCoreProvider.create(), LocalContext.current.filesDir, LocalContext.current.noBackupFilesDir)),
) {
    val state by viewModel.state.collectAsState()
    val recents by viewModel.recentDocuments.collectAsState()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    LaunchedEffect(viewModel) {
        viewModel.loadRecents()
        viewModel.startAutosave()
    }
    // Whenever Home shows, drop the cards whose document is gone — deleted, or its grant revoked — as the desktop drops missing files.
    // Also on every return to the app: a file deleted from the file manager meanwhile changes neither key otherwise.
    val homeShowing = showsHome(state)
    var resumes by remember { mutableIntStateOf(0) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle, viewModel) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) resumes++
            // From here on the system may kill the process.
            if (event == Lifecycle.Event.ON_STOP) viewModel.snapshotForRecovery()
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    LaunchedEffect(homeShowing, recents, resumes) {
        if (!homeShowing) return@LaunchedEffect
        val gone = withContext(Dispatchers.IO) { recents.filterNot { SafDocuments.isAvailable(context.contentResolver, it.uri) } }
        gone.forEach { entry ->
            viewModel.removeRecent(entry.uri)
            withContext(Dispatchers.IO) { SafDocuments.forget(context.contentResolver, entry.uri) }
        }
    }
    // What the launch was handed goes first: recovery is only offered once it is open, or failed to.
    var incomingSettled by remember { mutableStateOf(incoming == null) }
    if (incoming != null) {
        LaunchedEffect(incoming) {
            // Same path as the picker: Save writes back only when the sender granted a persistable write.
            val opened = withContext(Dispatchers.IO) { SafDocuments.open(context.contentResolver, incoming) }
            if (opened == null) viewModel.reportReadFailure() else viewModel.open(opened.displayName, opened.bytes, saveTarget = opened.saveTarget, recent = opened.recent)
            incomingSettled = true
        }
    }
    val recoveryOffer by viewModel.recoveryOffer.collectAsState()
    val recoveryWelcome = incomingSettled && recoveryOfferVisible(state)
    LaunchedEffect(recoveryWelcome, resumes) { if (recoveryWelcome) viewModel.offerRecovery() }
    var pickedTool by rememberSaveable { mutableStateOf<DocumentStartTool?>(null) }
    val savePdf = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val snapshot = viewModel.saveSnapshot() ?: return@launch
            val written = withContext(Dispatchers.IO) { SafDocuments.writeCopy(context.contentResolver, uri, snapshot.bytes) }
            if (written) viewModel.confirmSaved(snapshot) else viewModel.reportSaveFailure()
        }
    }
    val chooseStamp = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val bytes = withContext(Dispatchers.IO) {
                runCatching { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
            }
            if (bytes == null) viewModel.reportReadFailure() else viewModel.selectImageStamp(bytes)
        }
    }
    val chooseContentImage = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val bytes = withContext(Dispatchers.IO) {
                runCatching { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
            }
            if (bytes == null) viewModel.reportReadFailure() else viewModel.armImageInsert(bytes)
        }
    }
    val chooseReplacementImage = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) {
            viewModel.cancelImageReplacement(IMAGE_REPLACE_CANCELLED)
            return@rememberLauncherForActivityResult
        }
        scope.launch {
            val bytes = withContext(Dispatchers.IO) {
                runCatching { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
            }
            if (bytes == null) viewModel.cancelImageReplacement(IMAGE_UNREADABLE) else viewModel.replaceImage(bytes)
        }
    }
    val chooseWatermarkPicture = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val bytes = withContext(Dispatchers.IO) {
                runCatching { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
            }
            if (bytes == null) viewModel.watermarkPictureUnreadable() else viewModel.chooseWatermarkPicture(bytes)
        }
    }
    val openPdf = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val startTool = pickedTool
        pickedTool = null
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val opened = withContext(Dispatchers.IO) { SafDocuments.open(context.contentResolver, uri) }
            if (opened == null) viewModel.reportReadFailure() else viewModel.open(opened.displayName, opened.bytes, saveTarget = opened.saveTarget, startTool = startTool, recent = opened.recent)
        }
    }
    val addPdfs = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        scope.launch {
            val read = withContext(Dispatchers.IO) { uris.map { SafDocuments.read(context.contentResolver, it) } }
            // All or nothing: adding the readable half of a pick would leave the user to work out which half.
            if (read.any { it == null }) viewModel.reportReadFailure()
            else viewModel.importPdfs(read.filterNotNull().map { ImportSource(it.displayName, it.bytes) })
        }
    }
    val chooseExportFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { treeUri ->
        if (treeUri == null) {
            viewModel.cancelImageExport()
            return@rememberLauncherForActivityResult
        }
        scope.launch {
            viewModel.exportImages { fileName, mimeType, bytes -> SafExport.writeFile(context.contentResolver, treeUri, fileName, mimeType, bytes) }
        }
    }
    val saveExtract = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        if (uri == null) {
            viewModel.cancelPageExtract()
            return@rememberLauncherForActivityResult
        }
        scope.launch { viewModel.extractPages { bytes -> SafDocuments.writeCopy(context.contentResolver, uri, bytes) } }
    }
    val chooseSplitFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { treeUri ->
        if (treeUri == null) {
            viewModel.cancelPageSplit()
            return@rememberLauncherForActivityResult
        }
        scope.launch {
            viewModel.splitPages { fileName, bytes -> SafExport.writeFile(context.contentResolver, treeUri, fileName, "application/pdf", bytes) }
        }
    }
    val saveCompressed = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        if (uri == null) {
            viewModel.cancelCompress()
            return@rememberLauncherForActivityResult
        }
        scope.launch { viewModel.writeCompressed { bytes -> SafDocuments.writeCopy(context.contentResolver, uri, bytes) } }
    }
    val saveProtected = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        if (uri == null) {
            viewModel.cancelProtect()
            return@rememberLauncherForActivityResult
        }
        scope.launch {
            val created = withContext(Dispatchers.IO) { SafDocuments.created(context.contentResolver, uri) }
            viewModel.writeProtected(created.displayName, created.saveTarget) { bytes -> SafDocuments.writeCopy(context.contentResolver, uri, bytes) }
        }
    }
    val chooseCertificate = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val read = withContext(Dispatchers.IO) { SafDocuments.read(context.contentResolver, uri) }
            if (read == null) viewModel.reportReadFailure() else viewModel.chooseSigningCertificate(read.displayName, read.bytes)
        }
    }
    val saveSigned = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        if (uri == null) {
            viewModel.cancelSign()
            return@rememberLauncherForActivityResult
        }
        scope.launch {
            val created = withContext(Dispatchers.IO) { SafDocuments.created(context.contentResolver, uri) }
            viewModel.writeSigned(created.displayName, created.saveTarget) { bytes -> SafDocuments.writeCopy(context.contentResolver, uri, bytes) }
        }
    }
    ViewerScreen(
        state = state,
        onClose = viewModel::closeDocument,
        onCloseConfirmed = viewModel::confirmClose,
        onCloseCancelled = viewModel::cancelClose,
        onOpen = { pickedTool = null; openPdf.launch(arrayOf("application/pdf")) },
        onOpenTool = { tool -> pickedTool = tool; openPdf.launch(arrayOf("application/pdf")) },
        onOpenSample = { assetName, displayName ->
            scope.launch {
                val bytes = withContext(Dispatchers.IO) { runCatching { SampleDocument.read(context.assets, assetName) }.getOrNull() }
                if (bytes == null) {
                    viewModel.reportReadFailure()
                    return@launch
                }
                viewModel.open(displayName, bytes)
            }
        },
        recents = recents,
        recentActions = remember(viewModel) {
            RecentActions(
                onOpen = { entry ->
                    scope.launch {
                        val opened = withContext(Dispatchers.IO) { SafDocuments.open(context.contentResolver, Uri.parse(entry.uri)) }
                        if (opened != null) {
                            viewModel.open(opened.displayName, opened.bytes, saveTarget = opened.saveTarget, recent = opened.recent)
                            return@launch
                        }
                        // Gone for good (deleted, grant revoked) leaves the list; unreachable for now stays on it.
                        val gone = withContext(Dispatchers.IO) { !SafDocuments.isAvailable(context.contentResolver, entry.uri) }
                        if (gone) {
                            viewModel.removeRecent(entry.uri)
                            withContext(Dispatchers.IO) { SafDocuments.forget(context.contentResolver, entry.uri) }
                        }
                        viewModel.reportRecentUnavailable(entry.displayName, removed = gone)
                    }
                },
                onRemove = { entry ->
                    viewModel.removeRecent(entry.uri)
                    scope.launch(Dispatchers.IO) { SafDocuments.forget(context.contentResolver, entry.uri) }
                },
                thumbnail = viewModel::recentThumbnail,
            )
        },
        onPrevious = { viewModel.navigate(-1) },
        onNext = { viewModel.navigate(1) },
        onGoToPage = viewModel::goToPage,
        zoom = remember(viewModel) {
            ZoomActions(
                onZoomIn = viewModel::zoomIn,
                onZoomOut = viewModel::zoomOut,
                onFitWidth = viewModel::fitWidth,
                onFitPage = viewModel::fitPage,
                onPinch = viewModel::setZoom,
            )
        },
        onSearch = viewModel::search,
        onPreviousMatch = { viewModel.stepSearch(-1) },
        onNextMatch = { viewModel.stepSearch(1) },
        onPassword = viewModel::retryPassword,
        onPasswordCancel = viewModel::cancelPassword,
        onPrint = {
            scope.launch {
                val document = viewModel.printDocument() ?: return@launch
                try {
                    (context.getSystemService(Context.PRINT_SERVICE) as PrintManager)
                        .print(state.title, PdfPrintDocumentAdapter(context.applicationContext, document, state.title), null)
                } catch (error: RuntimeException) {
                    // The adapter owns the copy once the job exists; until then it is ours to close.
                    document.close()
                    throw error
                }
            }
        },
        onSave = {
            scope.launch {
                val save = viewModel.inPlaceSave() ?: return@launch
                val written = withContext(Dispatchers.IO) { SafDocuments.writeBack(context.contentResolver, save.target, save.snapshot.bytes) }
                if (written) viewModel.confirmSaved(save.snapshot) else viewModel.reportInPlaceSaveFailure(save)
            }
        },
        onSaveCopy = { savePdf.launch(state.title.ifBlank { "Document.pdf" }) },
        onShare = { scope.launch { shareDocument(context, viewModel, state.documentId) } },
        onChooseStamp = { chooseStamp.launch("image/*") },
        onPasteStamp = {
            val clip = context.getSystemService(ClipboardManager::class.java).primaryClip
            val description = clip?.description
            val mimeTypes = description?.let { d -> (0 until d.mimeTypeCount).map(d::getMimeType) }.orEmpty()
            val uris = clip?.let { c -> (0 until c.itemCount).map { c.getItemAt(it).uri?.toString() } }.orEmpty()
            val uri = pastableImageUri(mimeTypes, uris)
            if (uri == null) {
                viewModel.refusePaste()
            } else {
                scope.launch {
                    val bytes = withContext(Dispatchers.IO) {
                        runCatching { context.contentResolver.openInputStream(Uri.parse(uri))?.use { it.readBytes() } }.getOrNull()
                    }
                    if (bytes == null) viewModel.refusePaste(CLIPBOARD_IMAGE_UNREADABLE) else viewModel.pasteImageStamp(bytes)
                }
            }
        },
        onReplacementConfirmed = viewModel::confirmReplacement,
        onReplacementCancelled = viewModel::cancelReplacement,
        onPositionChanged = viewModel::onReaderPositionChanged,
        onScrollTargetConsumed = viewModel::consumeScrollTarget,
        onAnnotationRevealConsumed = viewModel::consumeAnnotationReveal,
        onAnnotationStep = viewModel::stepAnnotation,
        onAnnotationTool = viewModel::setAnnotationTool,
        onDisarmTool = viewModel::disarmAnnotationTool,
        onFreeTextConfirm = viewModel::confirmFreeText,
        onFreeTextCancel = viewModel::cancelFreeText,
        onEditText = viewModel::openFreeTextEditor,
        onNoteAdd = viewModel::addNote,
        onNoteCancel = viewModel::cancelNote,
        onNoteRead = viewModel::readNote,
        onCommentRead = viewModel::readComment,
        onNoteReadingClose = viewModel::closeNoteReading,
        onAnnotationGesture = viewModel::handlePageGesture,
        onAnnotationColor = viewModel::restyleSelected,
        onAnnotationGrow = viewModel::growSelected,
        onAnnotationResize = viewModel::openAnnotationResizer,
        onAnnotationResizeConfirm = viewModel::resizeAnnotation,
        onAnnotationResizeCancel = viewModel::cancelAnnotationResizer,
        onAnnotationPosition = viewModel::openAnnotationPositioner,
        onAnnotationPositionConfirm = viewModel::positionAnnotation,
        onAnnotationPositionCancel = viewModel::cancelAnnotationPositioner,
        onAnnotationDelete = viewModel::deleteSelected,
        onAnnotationUndo = viewModel::undoAnnotations,
        onAnnotationRedo = viewModel::redoAnnotations,
        onTextSelectionStart = viewModel::beginTextSelection,
        onTextSelectionMove = viewModel::extendTextSelection,
        onTextSelectionEnd = viewModel::endTextSelection,
        onSelectionHandleGrab = viewModel::grabSelectionHandle,
        onSelectWord = viewModel::selectWordAt,
        onCopySelection = {
            state.textSelection?.text?.let { text ->
                context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(state.title, text))
            }
            viewModel.clearTextSelection()
        },
        onShareSelection = {
            state.textSelection?.text?.let { text ->
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
                context.startActivity(Intent.createChooser(send, null))
            }
        },
        onClearSelection = viewModel::clearSelection,
        onImmersive = viewModel::setImmersive,
        onReadTab = viewModel::setReadTab,
        onOpenMetadata = viewModel::openMetadata,
        onMetadataChange = viewModel::editMetadata,
        onMetadataApply = viewModel::applyMetadata,
        onMetadataDismiss = viewModel::dismissMetadata,
        onOpenImageExport = viewModel::openImageExport,
        onImageExportChange = viewModel::editImageExport,
        // The choices are checked first; only a plan that will be accepted asks for a folder.
        onImageExportConfirm = { scope.launch { if (viewModel.planImageExport()) chooseExportFolder.launch(null) } },
        onImageExportDismiss = viewModel::dismissImageExport,
        onOpenPageExtract = viewModel::openPageExtract,
        onPageExtractChange = viewModel::editPageExtract,
        // Same order as Export images: only an accepted range asks where to write.
        onPageExtractConfirm = { scope.launch { viewModel.planPageExtract()?.let(saveExtract::launch) } },
        onPageExtractDismiss = viewModel::dismissPageExtract,
        onOpenPageSplit = viewModel::openPageSplit,
        onPageSplitChange = viewModel::editPageSplit,
        // Same order as Export images: only accepted cuts ask for a folder.
        onPageSplitConfirm = { scope.launch { if (viewModel.planPageSplit()) chooseSplitFolder.launch(null) } },
        onPageSplitDismiss = viewModel::dismissPageSplit,
        onOpenCompress = viewModel::openCompress,
        onCompressSelect = viewModel::selectCompressPreset,
        // The destination comes last: only a copy that came out smaller asks where to go.
        onCompressConfirm = { scope.launch { viewModel.compress()?.let(saveCompressed::launch) } },
        onCompressDismiss = viewModel::dismissCompress,
        onOpenProtect = viewModel::openProtect,
        // Passwords first, then where to write; the protected file is reopened once written.
        onProtectConfirm = { openPassword, permissionsPassword -> viewModel.confirmProtect(openPassword, permissionsPassword)?.let(saveProtected::launch) },
        onProtectDismiss = viewModel::dismissProtect,
        sign = remember(viewModel) {
            SignActions(
                onOpen = viewModel::openSign,
                onChooseCertificate = { chooseCertificate.launch(CERTIFICATE_MIME_TYPES) },
                onUnlock = viewModel::unlockSigningCertificate,
                onSelectIdentity = viewModel::selectSigningIdentity,
                // Who signs first, then where to write; the signed file is reopened once written.
                onSign = { viewModel.confirmSign()?.let(saveSigned::launch) },
                onDismiss = viewModel::dismissSign,
            )
        },
        drawnSignature = remember(viewModel) {
            DrawnSignatureActions(
                onOpen = viewModel::openSignaturePad,
                onUse = { documentId, strokes, strokeWidth, remember ->
                    scope.launch {
                        val png = withContext(Dispatchers.Default) { runCatching { signaturePng(strokes, strokeWidth) }.getOrNull() }
                        viewModel.useDrawnSignature(documentId, png, remember)
                    }
                },
                onCancel = viewModel::closeSignaturePad,
                saved = SavedSignatureActions(
                    onUse = viewModel::useSavedSignature,
                    onDrawNew = viewModel::drawNewSignature,
                    onDelete = viewModel::deleteSavedSignature,
                    onCancel = viewModel::closeSignatureChoice,
                ),
            )
        },
        organize = remember(viewModel) {
            OrganizeActions(
                onToggle = { if (viewModel.state.value.organize == null) viewModel.openOrganize() else viewModel.closeOrganize() },
                onMove = viewModel::organizeMove,
                onRotate = viewModel::organizeRotate,
                onDelete = viewModel::organizeDelete,
                onInsertBlank = viewModel::organizeInsertBlank,
                onThumbnail = viewModel::organizeThumbnail,
                onAddPdfs = { addPdfs.launch(arrayOf("application/pdf")) },
                onImportPassword = viewModel::retryImportPassword,
                onImportPasswordCancel = viewModel::cancelImportPassword,
                onImportWarningsAccept = viewModel::acceptImportWarnings,
                onImportWarningsDismiss = viewModel::dismissImportWarnings,
                onShow = viewModel::organizeShow,
                onMoveBlock = viewModel::organizeMoveBlock,
                onRotateBlock = viewModel::organizeRotateBlock,
                onDeleteBlock = viewModel::organizeDeleteBlock,
            )
        },
        formFields = remember(viewModel) {
            FormFieldActions(
                onToggle = { if (viewModel.state.value.formFields == null) viewModel.openFormFields() else viewModel.closeFormFields() },
                onFill = viewModel::fillFormField,
                onArm = viewModel::armFormField,
                onPageTap = viewModel::tapFormField,
                onResize = viewModel::resizeFormField,
                onDelete = viewModel::deleteFormField,
                onRename = viewModel::renameFormField,
                onRestyle = viewModel::restyleFormField,
                onResizeTo = viewModel::resizeFormFieldTo,
                onFocus = viewModel::focusFormField,
                onFocusRequestConsumed = viewModel::consumeFormFieldFocusRequest,
            )
        },
        contentEdit = remember(viewModel) {
            ContentEditActions(
                onToggle = { if (viewModel.state.value.contentEdit == null) viewModel.openContentEdit() else viewModel.closeContentEdit() },
                onPageShown = viewModel::contentPageShown,
                onTap = viewModel::tapContent,
                onRetype = viewModel::retypeTextBlock,
                onDeleteText = viewModel::deleteTextBlock,
                onMoveText = viewModel::armTextMove,
                onTextStyle = viewModel::toggleEditorTextStyle,
                onSelectionTextStyle = viewModel::toggleSelectionTextStyle,
                onDismiss = viewModel::dismissTextBlockEditor,
                onResize = viewModel::resizeImage,
                onDismissResizer = viewModel::dismissImageResizer,
                onMove = viewModel::armImageMove,
                onResizePath = viewModel::resizePath,
                onDismissShaper = viewModel::dismissPathShaper,
                onMovePath = viewModel::armPathMove,
                onDeletePath = viewModel::deletePath,
                onCancelMove = viewModel::cancelContentMove,
                onDelete = viewModel::deleteImage,
                // The core decodes PNG and JPEG; anything else is refused when it lands.
                onReplace = { documentId -> scope.launch { if (viewModel.prepareImageReplacement(documentId)) chooseReplacementImage.launch("image/*") } },
                onAddText = viewModel::armTextInsert,
                // The core decodes PNG and JPEG; anything else is refused when placed.
                onAddImage = { chooseContentImage.launch("image/*") },
                onCancelInsert = viewModel::cancelInsert,
                onInsertText = viewModel::insertText,
                onDismissInserter = viewModel::dismissTextInserter,
                onMarquee = viewModel::marqueeContent,
                onPress = viewModel::pressContent,
                onMoveSelection = viewModel::moveContentSelection,
                onDeleteSelection = viewModel::deleteContentSelection,
                onClearSelection = viewModel::clearContentSelection,
                onCopySelection = viewModel::copyContentSelection,
                onCutSelection = viewModel::cutContentSelection,
                onPasteContent = viewModel::armContentPaste,
                onDragPicked = viewModel::dragContent,
                onEditPicked = viewModel::editPickedContent,
            )
        },
        watermark = remember(viewModel) {
            WatermarkActions(
                onOpen = viewModel::openWatermark,
                onChange = viewModel::editWatermark,
                // The core decodes PNG and JPEG; anything else is refused on Add.
                onChoosePicture = { chooseWatermarkPicture.launch("image/*") },
                onAdd = viewModel::applyWatermark,
                onDismiss = viewModel::dismissWatermark,
            )
        },
        fileDrop = rememberFileDropActions(viewModel, scope),
    )
    recoveryOffer?.takeIf { recoveryWelcome }?.let { offer ->
        RecoveryDialog(offer, onRestore = viewModel::restoreRecovery, onDiscard = viewModel::discardRecovery, onLater = viewModel::keepRecoveryForLater)
    }
}
