import SwiftUI
import UniformTypeIdentifiers

/// The bytes a save produced, in the shape `.fileExporter` writes. Only ever
/// written: the shell reads documents through `.fileImporter`, so the
/// reading initializer exists because `FileDocument` requires it.
struct PdfFileDocument: FileDocument {
    static var readableContentTypes: [UTType] { [.pdf] }

    let bytes: Data

    init(bytes: Data) {
        self.bytes = bytes
    }

    init(configuration: ReadConfiguration) throws {
        guard let bytes = configuration.file.regularFileContents else {
            throw CocoaError(.fileReadCorruptFile)
        }
        self.bytes = bytes
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: bytes)
    }
}
