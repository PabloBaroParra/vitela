import SwiftUI
import UIKit

/// The system share sheet for one file. `ShareLink` would do this in plain
/// SwiftUI but needs iOS 16, past the shell's iOS 15 floor.
struct ShareSheet: UIViewControllerRepresentable {
    let file: URL
    /// `false` for a document that withholds printing (`/P` bit 3): the
    /// sheet's Print activity is left out, as the Print button would be.
    let allowsPrinting: Bool
    /// Called once the sheet closes, whether or not anything was sent.
    let onFinish: () -> Void

    /// The activities the sheet must not offer for this file.
    static func excludedActivityTypes(allowsPrinting: Bool) -> [UIActivity.ActivityType] {
        allowsPrinting ? [] : [.print]
    }

    func makeUIViewController(context: Context) -> UIActivityViewController {
        let controller = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        controller.excludedActivityTypes = Self.excludedActivityTypes(allowsPrinting: allowsPrinting)
        controller.completionWithItemsHandler = { _, _, _, _ in onFinish() }
        return controller
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
