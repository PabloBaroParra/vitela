import Foundation

/// An open that would replace a document with unsaved edits. macOS asks
/// with a modal alert that returns its answer; SwiftUI on iOS cannot block
/// for one, so the action waits here until the view's confirmation dialog
/// answers.
struct PendingOpen {
    let proceed: () -> Void
}

/// The guard in front of anything that replaces the open document. Saving
/// from the guard itself is left out on purpose: on iOS a save goes through
/// the system's export panel, and chaining an open behind it would leave the
/// user unsure which document they are about to see. Cancel, Save, then open.
extension ViewerViewModel {
    /// Runs `proceed` now when there is nothing to lose, otherwise once the
    /// user agrees to discard the changes.
    func proceedPastUnsavedChanges(_ proceed: @escaping () -> Void) {
        guard store.hasUnsavedChanges else { return proceed() }
        pendingOpen = PendingOpen(proceed: proceed)
    }

    func resolvePendingOpen(discard: Bool) {
        guard let pending = pendingOpen else { return }
        pendingOpen = nil
        if discard { pending.proceed() }
    }
}
