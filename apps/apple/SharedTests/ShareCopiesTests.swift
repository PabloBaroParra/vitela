import XCTest
@testable import Vitela

final class ShareCopiesTests: XCTestCase {
    private var root: URL!

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory
            .appendingPathComponent("vitela-share-copies-tests-\(UUID().uuidString)", isDirectory: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: root)
    }

    func testShareFileNamesAreSafeAndEndInPdf() {
        XCTAssertEqual(ShareCopies.fileName(for: "report"), "report.pdf")
        XCTAssertEqual(ShareCopies.fileName(for: "Report.PDF"), "Report.PDF")
        XCTAssertEqual(ShareCopies.fileName(for: " a/b:c.pdf "), "a_b_c.pdf")
        XCTAssertEqual(ShareCopies.fileName(for: "  "), "document.pdf")
        XCTAssertEqual(ShareCopies.fileName(for: ".."), "document.pdf")
    }

    func testEachShareGetsItsOwnFolderAndOldOnesAreSwept() throws {
        let first = try ShareCopies.write(Data("1".utf8), named: "a.pdf", under: root)
        let second = try ShareCopies.write(Data("2".utf8), named: "a.pdf", under: root)
        XCTAssertNotEqual(first.deletingLastPathComponent(), second.deletingLastPathComponent())
        XCTAssertEqual(try String(contentsOf: first), "1", "a recent copy may still be read by its target")

        let later = Date().addingTimeInterval(ShareCopies.lifetime + 60)
        let third = try ShareCopies.write(Data("3".utf8), named: "a.pdf", under: root, now: later)

        XCTAssertFalse(FileManager.default.fileExists(atPath: first.path))
        XCTAssertFalse(FileManager.default.fileExists(atPath: second.path))
        XCTAssertTrue(FileManager.default.fileExists(atPath: third.path))
    }
}
