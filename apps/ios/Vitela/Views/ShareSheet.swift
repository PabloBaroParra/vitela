import SwiftUI
import UIKit

/// The system share sheet for one file. `ShareLink` would do this in plain
/// SwiftUI but needs iOS 16, past the shell's iOS 15 floor.
struct ShareSheet: UIViewControllerRepresentable {
    let file: URL
    /// Called once the sheet closes, whether or not anything was sent.
    let onFinish: () -> Void

    func makeUIViewController(context: Context) -> UIActivityViewController {
        let controller = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        controller.completionWithItemsHandler = { _, _, _, _ in onFinish() }
        return controller
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
