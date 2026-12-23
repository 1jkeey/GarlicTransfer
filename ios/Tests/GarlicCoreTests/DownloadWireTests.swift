import XCTest
@testable import GarlicCore
final class DownloadWireTests:XCTestCase {
    func testNativeConsoleTransferCeiling() {
        let mib: UInt64 = 1024 * 1024
        XCTAssertTrue(ConsoleTransferLimits.supportsEntry(Int64(800 * mib)))
        XCTAssertTrue(ConsoleTransferLimits.supportsEntry(Int64(ConsoleTransferLimits.maxEntryBytes)))
        XCTAssertFalse(ConsoleTransferLimits.supportsEntry(Int64(ConsoleTransferLimits.maxEntryBytes + 1)))
        XCTAssertFalse(ConsoleTransferLimits.supportsEntry(0))
        XCTAssertFalse(ConsoleTransferLimits.supportsEntry(-1))
        XCTAssertFalse(ConsoleTransferLimits.supportsEntry(Int64.max))
        XCTAssertEqual(ConsoleTransferLimits.maxEntryBytes, UInt64(WorkerClient.maxRemoteInput))
        XCTAssertTrue(ConsoleTransferLimits.fitsAggregate(total: 800 * mib, adding: 224 * mib))
        XCTAssertFalse(ConsoleTransferLimits.fitsAggregate(total: 800 * mib, adding: 225 * mib))
        XCTAssertFalse(ConsoleTransferLimits.fitsAggregate(total: .max, adding: 1))
        // Native upload and download share the allocation ceiling.
        XCTAssertEqual(UInt64(UploadWire.maxImageSize), ConsoleTransferLimits.maxEntryBytes)
        XCTAssertTrue(UploadWire.supportsImageSize(800 * mib))
        XCTAssertTrue(UploadWire.supportsImageSize(ConsoleTransferLimits.maxEntryBytes))
        XCTAssertFalse(UploadWire.supportsImageSize(ConsoleTransferLimits.maxEntryBytes + 1))
        XCTAssertFalse(UploadWire.supportsImageSize(0))
        XCTAssertFalse(UploadWire.supportsImageSize(.max))
    }
    func testPowerBody() throws {
        let body=try DownloadWire.powerBody(approval:Data(repeating:42,count:32),hostID:"010203040506",firmware:"14230000",hardware:3)
        XCTAssertEqual(body.count,88)
        XCTAssertEqual(Data(body.prefix(32)),Data(repeating:42,count:32))
        XCTAssertEqual(Data(body[32..<38]),Data([1,2,3,4,5,6]))
        XCTAssertEqual(DownloadWire.read32(body,44),3)
        XCTAssertEqual(DownloadWire.read32(body,48),0x284)
        XCTAssertEqual(DownloadWire.read32(body,76),0x14230000)
        XCTAssertEqual(try DownloadWire.version("14230000"),0x140)
    }
    func testHeader() throws {
        let d=DownloadWire.request(0xb2,sub:2,version:0x140,size:8)
        XCTAssertEqual(try DownloadWire.response(d,cmd:0xb2,sub:2,limit:10).1,8)
        XCTAssertThrowsError(try DownloadWire.response(d,cmd:0xb2,sub:3,limit:10))
        XCTAssertThrowsError(try DownloadWire.response(d,cmd:0xb2,sub:2,limit:7))
    }
    func testFileHeader() throws {
        var d=Data(repeating:0,count:1304)
        d.replaceSubrange(0..<4,with:DownloadWire.le32(0x35504647))
        d.replaceSubrange(4..<8,with:DownloadWire.le32(12))
        let path=Data("/user/home/00000001/savedata_prospero/PPSA12345/sdimg_test".utf8)
        d.replaceSubrange(276..<276+path.count,with:path)
        XCTAssertEqual(try DownloadWire.fileRecord(d,entry:12).name,"sdimg_test")
        XCTAssertThrowsError(try DownloadWire.fileRecord(d,entry:13))
        d[274]=1
        XCTAssertTrue(try DownloadWire.fileRecord(d,entry:12).final)
    }
}
