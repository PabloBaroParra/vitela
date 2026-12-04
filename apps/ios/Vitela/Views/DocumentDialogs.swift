import SwiftUI

/// Everything Save, Share and the unsaved-changes guard put on screen: the
/// export panel, the share sheet, and the two questions they ask. Kept out of
/// `ViewerRootView` so that view stays about the page list and its toolbar.
struct DocumentDialogs: ViewModifier {
    @ObservedObject var model: ViewerViewModel

    func body(content: Content) -> some View {
        content
            .fileExporter(
                isPresented: isPresentingExporter,
                document: model.pendingSave?.document,
                contentType: .pdf,
                defaultFilename: model.pendingSave?.fileName,
                onCompletion: model.finishSave
            )
            .sheet(item: $model.pendingShare, onDismiss: model.finishShare) { share in
                ShareSheet(file: share.file, allowsPrinting: share.allowsPrinting, onFinish: model.finishShare)
            }
            .alert(signatureTitle, isPresented: isAskingAboutSignature) {
                // Cancel first and as the cancel role: the safe answer is the
                // default, as on Windows and macOS.
                Button("Cancel", role: .cancel) { model.answerSignatureQuestion(proceed: false) }
                Button(model.signatureQuestion == .share ? "Share Anyway" : "Save Anyway", role: .destructive) {
                    model.answerSignatureQuestion(proceed: true)
                }
            } message: {
                Text(signatureMessage)
            }
            .confirmationDialog(
                "Discard unsaved changes?",
                isPresented: isAskingToDiscard,
                titleVisibility: .visible
            ) {
                Button("Discard Changes", role: .destructive) { model.resolvePendingOpen(discard: true) }
                Button("Cancel", role: .cancel) { model.resolvePendingOpen(discard: false) }
            } message: {
                Text("Opening another document loses the changes made to this one. To keep them, cancel and save first.")
            }
    }

    private var isPresentingExporter: Binding<Bool> {
        Binding(
            get: { model.pendingSave != nil },
            set: { presented in if !presented { model.saveExporterDismissed() } }
        )
    }

    private var isAskingAboutSignature: Binding<Bool> {
        Binding(get: { model.signatureQuestion != nil }, set: { _ in })
    }

    private var isAskingToDiscard: Binding<Bool> {
        // No setter: a tap outside the dialog runs the cancel-role button,
        // and answering from the setter too could race the button's action.
        Binding(get: { model.pendingOpen != nil }, set: { _ in })
    }

    // Windows' `AskSignatureLossAsync` wording, as on macOS.
    private var signatureTitle: String {
        model.signatureQuestion == .share
            ? "Sharing will break this document's signature"
            : "Saving will break this document's signature"
    }

    private var signatureMessage: String {
        let verb = model.signatureQuestion == .share ? "Sharing sends a rewritten copy" : "Saving rewrites the file"
        let keep = model.signatureQuestion == .share
            ? "To send a copy that still verifies, cancel and share the original file instead."
            : "To keep a copy that still verifies, cancel and keep the original file."
        return """
            This document is signed. \(verb), so the signature will no longer match what it covers.

            It is not removed: the result still carries the signature, and PDF readers will report it as invalid rather than missing.

            \(keep)
            """
    }
}
