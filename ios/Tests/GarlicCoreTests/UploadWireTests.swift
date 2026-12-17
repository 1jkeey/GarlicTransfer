import Foundation
import XCTest
@testable import GarlicCore

final class UploadWireTests:XCTestCase {
    func testRestoreImageSizeLimit() {
        let cap:UInt64=1024*1024*1024
        XCTAssertFalse(UploadWire.supportsImageSize(0))
        XCTAssertTrue(UploadWire.supportsImageSize(cap))
        XCTAssertFalse(UploadWire.supportsImageSize(cap+1))
    }
    func testLargeRecordRoundTrip()throws {
        let path="/user/home/00000001/savedata_prospero/PPSA12345/sdimg_SAVE"
        let size=UInt64(UploadWire.maxImageSize)
        let data=try UploadWire.record(entry:1,path:path,size:size)
        XCTAssertEqual(try DownloadWire.fileRecord(data,entry:1).size,size)
        XCTAssertEqual(PairingWire.read64(data,32),size)
        let restored=try UploadWire.restoredRecord(data,originalEntry:1,entry:2,path:path,size:size)
        XCTAssertTrue(try UploadWire.validateRestoredRecord(restored,entry:2,path:path,size:size))
    }
    func testRecordRoundTrip()throws {
        let path="/user/home/00000001/savedata_prospero/PPSA12345/sdimg_SAVE"
        let data=try UploadWire.record(entry:65536,path:path,size:12345)
        let parsed=try DownloadWire.fileRecord(data,entry:65536)
        XCTAssertEqual(parsed.path,path)
        XCTAssertEqual(parsed.size,12345)
        XCTAssertEqual(PairingWire.read64(data,32),12345)
        XCTAssertFalse(parsed.final)
        XCTAssertTrue(try DownloadWire.fileRecord(UploadWire.final(entry:65536),entry:65536).final)
    }
    func testRecordCarriesFileTimes()throws {
        // GarlicTransfer Enhanced 0.5.5: without times the PS5 showed 1/1/1970.
        let path="/user/home/00000001/savedata_prospero/PPSA12345/sdimg_SAVE"
        let saved=Date(timeIntervalSince1970:1_765_000_000)
        let data=try UploadWire.record(entry:1,path:path,size:10,modified:saved)
        XCTAssertEqual(PairingWire.read64(data,0xD0),1_765_000_000)
        XCTAssertEqual(PairingWire.read64(data,0xF8),1_765_000_000)
        XCTAssertGreaterThan(PairingWire.read64(data,0xC0) ?? 0,1_765_000_000)
        XCTAssertEqual(try DownloadWire.fileRecord(data,entry:1).size,10)
    }
        func testInvalidDestination() {
        for path in ["/user/home/00000001/savedata_prospero/PPSA12345/../foo","/user/home/not-user/savedata_prospero/PPSA12345/save","/user/home/00000001/savedata_prospero/PPSA12345/.."] {
            XCTAssertThrowsError(try UploadWire.record(entry:1,path:path,size:1))
        }
    }
}

final class RestoredRecordTests:XCTestCase {
    func testOriginalAttributesPreserved()throws {
        let path="/user/home/00000001/savedata_prospero/PPSA01547/sdimg_test"
        var original=try UploadWire.record(entry:5,path:path,size:100)
        original[100]=42
        let result=try UploadWire.restoredRecord(original,originalEntry:5,entry:5,path:path,size:200)
        XCTAssertEqual(result[100],42)
        XCTAssertTrue(try UploadWire.validateRestoredRecord(result,entry:5,path:path,size:200))
        XCTAssertFalse(try UploadWire.validateRestoredRecord(result,entry:5,path:path,size:100))
    }
}

final class OriginalFinalRecordTests:XCTestCase {
    func testOriginalFinalAttributesPreserved()throws {
        var original=UploadWire.final(entry:5)
        original[100]=42
        let result=try UploadWire.restoredFinal(original,originalEntry:5,entry:6)
        XCTAssertEqual(result[100],42)
        XCTAssertTrue(try DownloadWire.fileRecord(result,entry:6).final)
        XCTAssertThrowsError(try UploadWire.restoredFinal(original,originalEntry:7,entry:6))
    }
}
