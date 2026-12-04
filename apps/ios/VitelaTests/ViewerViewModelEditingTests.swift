import XCTest
@testable import Vitela

/// Page edits, undo, Save, Share and the unsaved-changes guard, driven
/// through the iOS view model against the shared fake core.
final class ViewerViewModelEditingTests: XCTestCase {
    private var shareRoot: URL!

    override func setUpWithError() throws {
        shareRoot = FileManager.default.temporaryDirectory
            .appendingPathComponent("vitela-ios-share-tests-\(UUID().uuidString)", isDirectory: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: shareRoot)
    }

    private func openModel(_ client: FakePdfCoreClient) -> ViewerViewModel {
        let model = ViewerViewModel(store: ViewerStore(client: client), sampleLoader: { Data([1]) })
        model.shareRoot = shareRoot
        model.openSample()
        waitUntil({ model.store.state == .loaded }, "the sample never opened")
        return model
    }

    private func twoPages() -> FakePdfCoreClient {
        FakePdfCoreClient(pages: [PageDimensions(width: 612, height: 792), PageDimensions(width: 612, height: 792)])
    }

    private func editedModel(_ client: FakePdfCoreClient) -> ViewerViewModel {
        let model = openModel(client)
        model.rotate(page: 0, clockwise: true)
        waitUntil({ model.store.hasUnsavedChanges }, "the rotation never landed")
        return model
    }

    // MARK: - Pages

    func testRotatingAPageReachesTheCoreAndLeavesAnUndoableUnsavedChange() {
        let client = twoPages()
        let model = editedModel(client)

        XCTAssertEqual(client.pageEdits, [.rotate(page: 0, degrees: 90)])
        XCTAssertTrue(model.store.canUndo)
        XCTAssertEqual(model.store.editStatus, "Page rotated. Changes are pending save.")
    }

    func testPageMenuEditsMapToTheCoreEdits() {
        let client = twoPages()
        let model = openModel(client)

        model.rotate(page: 1, clockwise: false)
        waitUntil({ client.pageEdits.count == 1 && model.store.canEditPages }, "rotate never landed")
        model.insertBlankPage(after: 0)
        waitUntil({ client.pageEdits.count == 2 && model.store.canEditPages }, "insert never landed")
        model.move(page: 0, by: 1)
        waitUntil({ client.pageEdits.count == 3 && model.store.canEditPages }, "move never landed")
        model.delete(page: 2)
        waitUntil({ client.pageEdits.count == 4 && model.store.canEditPages }, "delete never landed")

        XCTAssertEqual(client.pageEdits, [
            .rotate(page: 1, degrees: -90),
            .insertBlank(at: 1, orientation: .portrait),
            .move(from: 0, to: 1),
            .remove(page: 2),
        ])
    }

    func testMovingTheLastPageDownIsRefusedWithoutReachingTheCore() {
        let client = twoPages()
        let model = openModel(client)

        model.move(page: 1, by: 1)

        XCTAssertTrue(client.pageEdits.isEmpty)
        XCTAssertEqual(model.store.editStatus, "Invalid page position.")
    }

    func testUndoAfterAPageEditReDerivesTheLayout() {
        let client = twoPages()
        let model = editedModel(client)
        let refreshesBefore = client.refreshPreviewCount

        model.undo()

        waitUntil({ client.refreshPreviewCount > refreshesBefore }, "undo never refreshed the layout")
        XCTAssertFalse(model.store.canUndo)
    }

    // MARK: - Save

    func testSaveHandsTheBytesToTheExporterAndMarksTheDocumentSavedOnSuccess() throws {
        let client = twoPages()
        let model = editedModel(client)

        model.save()

        waitUntil({ model.pendingSave != nil }, "the save bytes never arrived")
        XCTAssertEqual(model.pendingSave?.document.bytes, client.savedBytes)
        XCTAssertEqual(model.pendingSave?.fileName, "vitela-sample.pdf")
        XCTAssertTrue(model.isExporting)
        XCTAssertFalse(model.canExport, "a second tap must not start a parallel save")

        model.finishSave(.success(URL(fileURLWithPath: "/tmp/out.pdf")))

        XCTAssertNil(model.pendingSave)
        XCTAssertFalse(model.isExporting)
        XCTAssertFalse(model.store.hasUnsavedChanges)
    }

    func testCancellingTheExporterKeepsTheChangesUnsaved() {
        let model = editedModel(twoPages())
        model.save()
        waitUntil({ model.pendingSave != nil }, "the save bytes never arrived")

        model.finishSave(.failure(NSError(domain: NSCocoaErrorDomain, code: NSUserCancelledError)))

        XCTAssertFalse(model.isExporting)
        XCTAssertTrue(model.store.hasUnsavedChanges)
        XCTAssertEqual(model.store.editStatus, "Save cancelled.")
    }

    func testAnExporterClosedWithoutAResultIsCancelledButALateSuccessStillCounts() {
        let model = editedModel(twoPages())
        model.save()
        waitUntil({ model.pendingSave != nil }, "the save bytes never arrived")

        model.saveExporterDismissed()
        waitUntil({ !model.isExporting }, "the dismissal was never treated as a cancellation")
        XCTAssertEqual(model.store.editStatus, "Save cancelled.")
        XCTAssertTrue(model.store.hasUnsavedChanges)

        model.finishSave(.success(URL(fileURLWithPath: "/tmp/out.pdf")))

        XCTAssertFalse(model.store.hasUnsavedChanges, "the file did reach disk")
    }

    func testASignedDocumentAsksFirstAndDecliningWritesNothing() {
        let client = twoPages()
        client.invalidatesSignatures = true
        let model = editedModel(client)

        model.save()
        waitUntil({ model.signatureQuestion == .save }, "the signature question never came up")
        model.answerSignatureQuestion(proceed: false)

        XCTAssertNil(model.pendingSave)
        XCTAssertFalse(model.isExporting)
        XCTAssertTrue(client.saveAcknowledgements.isEmpty)
        XCTAssertEqual(model.store.editStatus, "Save cancelled.")
    }

    func testASignedDocumentSavesOnceTheLossIsAccepted() {
        let client = twoPages()
        client.invalidatesSignatures = true
        let model = editedModel(client)

        model.save()
        waitUntil({ model.signatureQuestion == .save }, "the signature question never came up")
        model.answerSignatureQuestion(proceed: true)

        waitUntil({ model.pendingSave != nil }, "the save bytes never arrived")
        XCTAssertEqual(client.saveAcknowledgements, [true])
    }

    func testAFailedSaveReportsWhyAndReleasesTheButtons() {
        let client = twoPages()
        client.saveError = EditFailure.failed("disk full")
        let model = editedModel(client)

        model.save()

        waitUntil({ !model.isExporting }, "the failure never landed")
        XCTAssertNil(model.pendingSave)
        XCTAssertTrue(model.store.editStatus.contains("disk full"), model.store.editStatus)
    }

    // MARK: - Share

    func testShareWritesAPrivateCopyNamedAfterTheDocument() throws {
        let client = twoPages()
        let model = editedModel(client)

        model.share()

        waitUntil({ model.pendingShare != nil }, "the shared copy never arrived")
        let file = try XCTUnwrap(model.pendingShare?.file)
        XCTAssertTrue(file.path.hasPrefix(shareRoot.path))
        XCTAssertEqual(file.lastPathComponent, "vitela-sample.pdf")
        XCTAssertEqual(try Data(contentsOf: file), client.savedBytes)

        model.finishShare()
        model.finishShare()

        XCTAssertNil(model.pendingShare)
        XCTAssertFalse(model.isExporting)
        XCTAssertTrue(model.store.hasUnsavedChanges, "sharing a copy is not saving")
    }

    /// A document that withholds printing (`/P` bit 3) keeps Print out of the
    /// share sheet, as the Print button keeps it out of the toolbar.
    func testShareOfAnUnprintableDocumentLeavesPrintOutOfTheSheet() throws {
        let client = twoPages()
        client.printingPermitted = false
        let model = openModel(client)

        model.share()

        waitUntil({ model.pendingShare != nil }, "the shared copy never arrived")
        let share = try XCTUnwrap(model.pendingShare)
        XCTAssertFalse(share.allowsPrinting)
        XCTAssertEqual(ShareSheet.excludedActivityTypes(allowsPrinting: share.allowsPrinting), [.print])
        model.finishShare()
    }

    func testShareOfAPrintableDocumentKeepsPrintInTheSheet() throws {
        let model = openModel(twoPages())

        model.share()

        waitUntil({ model.pendingShare != nil }, "the shared copy never arrived")
        let share = try XCTUnwrap(model.pendingShare)
        XCTAssertTrue(share.allowsPrinting)
        XCTAssertEqual(ShareSheet.excludedActivityTypes(allowsPrinting: share.allowsPrinting), [])
        model.finishShare()
    }

    func testShareBeforeOpeningAnythingExplainsWhy() {
        let model = ViewerViewModel(store: ViewerStore(client: twoPages()))

        model.share()

        XCTAssertEqual(model.store.editStatus, "Open a PDF before sharing.")
        XCTAssertFalse(model.isExporting)
    }

    // MARK: - Unsaved changes

    func testOpeningOverUnsavedChangesWaitsForTheUser() {
        let client = twoPages()
        let model = editedModel(client)
        let opensBefore = client.openedBytes.count

        model.openSample()

        XCTAssertNotNil(model.pendingOpen)
        model.resolvePendingOpen(discard: false)
        XCTAssertNil(model.pendingOpen)
        XCTAssertTrue(model.store.hasUnsavedChanges)
        XCTAssertEqual(client.openedBytes.count, opensBefore)

        model.selectDocument()
        XCTAssertFalse(model.isSelectingDocument, "the picker waits for the answer too")
        model.resolvePendingOpen(discard: true)
        XCTAssertTrue(model.isSelectingDocument)
    }

    func testDiscardingOpensTheNewDocument() {
        let client = twoPages()
        let model = editedModel(client)
        let opensBefore = client.openedBytes.count

        model.openSample()
        model.resolvePendingOpen(discard: true)

        waitUntil({ client.openedBytes.count > opensBefore }, "the sample never reopened")
        waitUntil({ !model.store.hasUnsavedChanges }, "the new document should start clean")
    }

    func testNothingToLoseOpensWithoutAsking() {
        let model = openModel(twoPages())

        model.selectDocument()

        XCTAssertNil(model.pendingOpen)
        XCTAssertTrue(model.isSelectingDocument)
    }
}
