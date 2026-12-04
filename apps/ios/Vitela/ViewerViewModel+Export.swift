import Foundation

/// What an export is for: Save writes the bytes where the user picks through
/// the system's export panel; Share hands a private copy to the share sheet.
enum ExportPurpose {
    case save, share

    var cancelled: String {
        switch self {
        case .save: return "Save cancelled."
        case .share: return "Share cancelled."
        }
    }
}

/// Bytes computed for a save, waiting on the export panel. The request is
/// kept so the store only marks the revision it was computed from as saved.
struct PendingSave {
    let document: PdfFileDocument
    let fileName: String
    let request: ViewerStore.SaveRequest
}

/// A shared copy waiting on the share sheet.
struct PendingShare: Identifiable {
    let file: URL
    /// Whether the document lets itself be printed (`/P` bit 3) — the
    /// store's cached `printingRefusal`, read when the share began. The share
    /// sheet leaves Print out when it does not.
    let allowsPrinting: Bool
    var id: URL { file }
}

/// Save and Share. Mirrors macOS' `ViewerViewModel+Save.swift` and
/// `+Share.swift` (and through them Windows' `MainWindow.Save.cs` /
/// `.Share.cs`): ask about signatures first, compute the bytes off the main
/// thread, then hand them to the platform. What differs is the hand-off —
/// iOS has no save panel that returns a URL to write to, so Save gives the
/// bytes to `.fileExporter`, which writes them itself — and that every
/// question is answered by the view later rather than by a modal call.
extension ViewerViewModel {
    var canExport: Bool { store.pageCount > 0 && !isExporting }

    var suggestedFileName: String { ShareCopies.fileName(for: documentName ?? "") }

    func save() { beginExport(.save) }

    func share() { beginExport(.share) }

    /// The answer to the signature-loss question raised for `signatureQuestion`.
    func answerSignatureQuestion(proceed: Bool) {
        guard let purpose = signatureQuestion else { return }
        signatureQuestion = nil
        if proceed {
            produce(purpose, acknowledgingSignatureLoss: true)
        } else {
            finishExport(purpose.cancelled)
        }
    }

    /// What `.fileExporter` reported. A dismissed panel arrives as a
    /// cancellation error, the same way a dismissed importer does.
    func finishSave(_ result: Result<URL, Error>) {
        guard let pending = pendingSave ?? unansweredSave else { return }
        pendingSave = nil
        unansweredSave = nil
        switch result {
        case .success:
            store.applySaved(pending.request)
            isExporting = false
        case let .failure(error) where (error as NSError).code == NSUserCancelledError:
            finishExport(ExportPurpose.save.cancelled)
        case let .failure(error):
            finishExport("Could not save: \(error.localizedDescription)")
        }
    }

    /// The export panel went away. SwiftUI does not promise whether that
    /// comes before or after its result, or that a dismissal reports one at
    /// all; so one run-loop turn later, a save still unanswered is reported
    /// as cancelled — and kept, in case its result is merely late
    /// (`finishSave` then corrects the status and marks it saved).
    func saveExporterDismissed() {
        DispatchQueue.main.async { [weak self] in
            guard let self, let pending = self.pendingSave else { return }
            self.pendingSave = nil
            self.unansweredSave = pending
            self.finishExport(ExportPurpose.save.cancelled)
        }
    }

    /// The share sheet closed, whether or not anything was sent. Called by
    /// both the sheet's dismissal and the activity controller's completion,
    /// in either order, so it keys off `isExporting` rather than
    /// `pendingShare` (the sheet's binding clears that first). The copy stays
    /// on disk for the next share's sweep: a target may still be reading it.
    func finishShare() {
        pendingShare = nil
        guard isExporting, pendingSave == nil, signatureQuestion == nil else { return }
        finishExport("")
    }

    private func beginExport(_ purpose: ExportPurpose) {
        guard !isExporting else { return }
        guard store.pageCount > 0, let probe = store.beginSave(acknowledgingSignatureLoss: false) else {
            store.editStatus = purpose == .save ? "Open a PDF before saving." : "Open a PDF before sharing."
            return
        }
        isExporting = true
        unansweredSave = nil
        operationQueue.addOperation { [weak self] in
            guard let self else { return }
            let invalidates = self.store.saveWillInvalidateSignatures(for: probe)
            DispatchQueue.main.async {
                switch invalidates {
                case let .failure(failure):
                    self.finishExport(failure.localizedDescription)
                case .success(true):
                    self.signatureQuestion = purpose
                case .success(false):
                    self.produce(purpose, acknowledgingSignatureLoss: false)
                }
            }
        }
    }

    private func produce(_ purpose: ExportPurpose, acknowledgingSignatureLoss: Bool) {
        guard let request = store.beginSave(acknowledgingSignatureLoss: acknowledgingSignatureLoss) else {
            return finishExport("The document is no longer open.")
        }
        let fileName = suggestedFileName
        let root = shareRoot
        let allowsPrinting = store.printingRefusal == nil
        operationQueue.addOperation { [weak self] in
            guard let self else { return }
            let bytes = self.store.saveResult(for: request).mapError { $0 as Error }
            switch purpose {
            case .save:
                DispatchQueue.main.async {
                    switch bytes {
                    case let .success(bytes):
                        self.pendingSave = PendingSave(document: PdfFileDocument(bytes: bytes), fileName: fileName, request: request)
                    case let .failure(error):
                        self.finishExport("Could not save: \(error.localizedDescription)")
                    }
                }
            case .share:
                let written = bytes.flatMap { bytes in Result { try ShareCopies.write(bytes, named: fileName, under: root) } }
                DispatchQueue.main.async {
                    switch written {
                    case let .success(file):
                        self.pendingShare = PendingShare(file: file, allowsPrinting: allowsPrinting)
                    case let .failure(error):
                        self.finishExport("Could not share: \(error.localizedDescription)")
                    }
                }
            }
        }
    }

    private func finishExport(_ status: String) {
        isExporting = false
        store.editStatus = status
    }
}
