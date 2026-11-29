// The private copies a share hands to another app. Shared by the macOS and
// iOS shells: both write the document as a save would, pending edits
// included, into a fresh folder the share target reads from, and sweep
// copies older than an hour on the next share — the picker returns while a
// target may still be reading the file. Mirrors Windows'
// `MainWindow.Share.cs` (`ShareFileName.For`, `ShareCopyLifetime`).
import Foundation

enum ShareCopies {
    /// How long a shared copy outlives its share — Windows' `ShareCopyLifetime`.
    static let lifetime: TimeInterval = 60 * 60

    /// Where shared copies are written by default, one fresh folder per share.
    static var defaultRoot: URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("Vitela", isDirectory: true)
            .appendingPathComponent("Share", isDirectory: true)
    }

    /// `"report"` → `"report.pdf"`; never a path, never empty — Windows'
    /// `ShareFileName.For` with the characters an Apple file name cannot hold.
    static func fileName(for displayName: String) -> String {
        let cleaned = String(displayName.trimmingCharacters(in: .whitespacesAndNewlines).map { "/:".contains($0) ? "_" : $0 })
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let name = cleaned.isEmpty || cleaned == "." || cleaned == ".." ? "document" : cleaned
        return name.lowercased().hasSuffix(".pdf") ? name : name + ".pdf"
    }

    /// One fresh folder per share, so two shares never race over one name.
    static func write(_ bytes: Data, named fileName: String, under root: URL, now: Date = Date()) throws -> URL {
        sweep(under: root, now: now)
        let folder = root.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appendingPathComponent(fileName)
        try bytes.write(to: file, options: .atomic)
        return file
    }

    /// Removes share folders older than `lifetime`. One a target still holds
    /// stays for the next sweep.
    static func sweep(under root: URL, now: Date = Date()) {
        let folders = (try? FileManager.default.contentsOfDirectory(
            at: root, includingPropertiesForKeys: [.creationDateKey], options: [.skipsHiddenFiles]
        )) ?? []
        for folder in folders {
            guard let created = try? folder.resourceValues(forKeys: [.creationDateKey]).creationDate,
                  now.timeIntervalSince(created) > lifetime
            else { continue }
            try? FileManager.default.removeItem(at: folder)
        }
    }
}
