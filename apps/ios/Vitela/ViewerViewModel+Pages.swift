import Foundation

/// Page edits (turn, delete, insert, move) and the undo/redo that walks
/// them back. The edits are store state (`ViewerStore+Pages.swift`), the
/// same request/result/apply triple macOS drives; what lives here is getting
/// the core work onto the serial queue, behind any render of the old layout.
extension ViewerViewModel {
    func editPages(_ edit: PageEdit) {
        enqueuePageWork(store.beginPageEdit(edit))
    }

    func rotate(page: Int, clockwise: Bool) {
        editPages(.rotate(page: page, degrees: clockwise ? 90 : -90))
    }

    func delete(page: Int) {
        editPages(.remove(page: page))
    }

    /// A blank A4 page right after `page`, as Windows and Linux add it.
    func insertBlankPage(after page: Int) {
        editPages(.insertBlank(at: page + 1, orientation: .portrait))
    }

    /// Moves `page` one place towards the start (`by: -1`) or the end (`+1`).
    /// A step past either end is refused by `PageEdit.refusal` and reported.
    func move(page: Int, by step: Int) {
        editPages(.move(from: page, to: page + step))
    }

    /// After an undo or redo, a session that ever edited its pages re-derives
    /// the layout (`ViewerStore.beginPageRefresh`).
    func undo() {
        store.undo()
        enqueuePageWork(store.beginPageRefresh())
    }

    func redo() {
        store.redo()
        enqueuePageWork(store.beginPageRefresh())
    }

    func enqueuePageWork(_ request: ViewerStore.PageWorkRequest?) {
        guard let request else { return }
        operationQueue.addOperation { [weak self] in
            guard let self else { return }
            let outcome = self.store.pageWorkResult(for: request)
            DispatchQueue.main.async { self.store.applyPageWork(outcome, for: request) }
        }
    }
}
