import SwiftUI

/// The strip above each page: its number, and a menu of what can be done to
/// that page. A menu button rather than a long-press context menu on the page
/// itself, because a long press on the page already starts a text selection
/// (`SelectionOverlay`).
struct PageHeader: View {
    let page: Int
    let pageCount: Int
    let enabled: Bool
    let onRotate: (_ clockwise: Bool) -> Void
    let onInsertBlank: () -> Void
    let onMove: (_ step: Int) -> Void
    let onDelete: () -> Void

    @State private var confirmingDelete = false

    var body: some View {
        HStack {
            Text("Page \(page + 1) of \(pageCount)")
                .font(.caption)
                .foregroundStyle(.secondary)
            Spacer()
            Menu {
                Button { onRotate(false) } label: { Label("Rotate Left", systemImage: "rotate.left") }
                Button { onRotate(true) } label: { Label("Rotate Right", systemImage: "rotate.right") }
                Button(action: onInsertBlank) { Label("Insert Blank Page After", systemImage: "doc.badge.plus") }
                Button { onMove(-1) } label: { Label("Move Up", systemImage: "arrow.up") }
                    .disabled(page == 0)
                Button { onMove(1) } label: { Label("Move Down", systemImage: "arrow.down") }
                    .disabled(page + 1 >= pageCount)
                // Deleting asks first; the other edits are one undo away and
                // visibly reversible, a vanished page is easy to miss.
                Button(role: .destructive) { confirmingDelete = true } label: {
                    Label("Delete Page", systemImage: "trash")
                }
                .disabled(pageCount <= 1)
            } label: {
                Image(systemName: "ellipsis.circle")
                    .imageScale(.large)
                    .accessibilityLabel("Actions for page \(page + 1)")
            }
            .disabled(!enabled)
        }
        .confirmationDialog("Delete page \(page + 1)?", isPresented: $confirmingDelete, titleVisibility: .visible) {
            Button("Delete Page", role: .destructive, action: onDelete)
        } message: {
            Text("You can undo this until you open another document.")
        }
    }
}
