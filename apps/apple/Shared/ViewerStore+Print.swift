// Shared by the macOS and iOS shells — see PdfCore.swift for the rule about
// not importing AppKit or UIKit here.
import CoreGraphics
import Foundation

/// One print job's view of the document, taken when the user asks to print.
/// Like `RenderRequest`, it carries its own document, so a page rendered for
/// the printer never reads back into the store — and a document opened while
/// the dialog is up does not change what this job prints.
struct PrintRequest {
    let generation: UInt
    let document: any PdfDocument
    let pages: [PageDimensions]
}

/// Printing, mirroring the Linux (`app/print.rs`) and Windows
/// (`MainWindow.Print.cs`) shells: each page is rasterized once, on demand,
/// at a fixed print-quality DPI — independent of the viewer's zoom and of its
/// render queue, so a page scrolling out of view can never supersede a page
/// the printer still needs.
///
/// An annotated session prints its output snapshot, as Linux and Windows do,
/// or the printout would miss what the overlay draws — see
/// `ViewerStore+OutputSnapshot.swift`.
///
/// A document that withholds printing (`/P` bit 3, the core's
/// `printing_is_allowed`) is refused before anything is rasterized, with the
/// sentence the web and Windows show.
extension ViewerStore {
    static let printingRefusalMessage = "This document does not permit printing."

    /// Called by `resetEditing` once a document has replaced the previous
    /// one: reads the permission into `printingRefusal` once, so the Print
    /// button, ⌘P and the share sheet never ask the core — whose call takes
    /// the document lock a background save or compress holds — on a redraw.
    func resetPrinting() {
        guard let document, !client.printingAllowed(document: document) else {
            printingRefusal = nil
            return
        }
        printingRefusal = Self.printingRefusalMessage
    }

    /// Full-quality rasterization for the printer; the platform scales the
    /// bitmap onto the paper.
    static let printDpi = 300
    /// The print dialog's preview is a thumbnail of the paper, so a
    /// screen-grade DPI is plenty — the same value Windows previews at.
    static let printPreviewDpi = 144

    /// `nil` when there is nothing to print; the status line says why.
    func beginPrint() -> PrintRequest? {
        guard let document else {
            editStatus = "Open a PDF before printing."
            return nil
        }
        guard !document.pages.isEmpty else {
            editStatus = "The PDF has no pages to print."
            return nil
        }
        if let refusal = printingRefusal {
            editStatus = refusal
            return nil
        }
        // On the main thread: `NSPrintOperation` draws there anyway, and the
        // snapshot is one save the reader asked for by printing.
        switch outputDocument(for: OutputSource(document: document, annotated: !annotations.isEmpty)) {
        case let .success(output):
            return PrintRequest(generation: generation, document: output, pages: output.pages)
        case let .failure(failure):
            editStatus = "Could not prepare the document for printing: \(failure.localizedDescription)"
            return nil
        }
    }

    /// Thread-safe, like `renderResult(for:)`: touches only the immutable
    /// client and the request's own document. `nil` when the page cannot be
    /// rendered or the core returned an unusable buffer — the job prints that
    /// page blank rather than aborting, which is what Linux does too.
    func printPage(_ page: Int, for request: PrintRequest, dpi: Int) -> RenderedPage? {
        guard request.pages.indices.contains(page),
              let image = try? client.render(document: request.document, page: page, dpi: dpi),
              isDisplayable(image)
        else { return nil }
        return image
    }
}

enum PrintLayout {
    /// The largest rect with `page`'s aspect ratio that fits `bounds`,
    /// centred in it — a page is scaled to the paper, never cropped or
    /// stretched.
    static func fit(_ page: PageDimensions, in bounds: CGRect) -> CGRect {
        guard page.width > 0, page.height > 0, bounds.width > 0, bounds.height > 0 else { return .zero }
        let scale = min(bounds.width / CGFloat(page.width), bounds.height / CGFloat(page.height))
        let size = CGSize(width: CGFloat(page.width) * scale, height: CGFloat(page.height) * scale)
        return CGRect(
            x: bounds.midX - size.width / 2,
            y: bounds.midY - size.height / 2,
            width: size.width,
            height: size.height
        )
    }
}
