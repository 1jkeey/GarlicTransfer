import Foundation

/// Source-server file records, matching the upstream GarlicTransfer GFP5 layout.
public enum UploadWire {
    public static let maxImageSize=Int(ConsoleTransferLimits.maxEntryBytes)

    public static func supportsImageSize(_ size:UInt64)->Bool {
        size>0 && size<=UInt64(maxImageSize)
    }
    /// File times of a record, in seconds since 1970 (as the PS5 sends them): 0xC0 access, 0xD0
    /// modification, 0xE0 change, 0xF8 creation. Left at zero, the PS5 dates the save 1/1/1970.
    /// GarlicTransfer Enhanced 0.5.5.
    public static let timeOffsets=(accessed:0xC0,modified:0xD0,changed:0xE0,created:0xF8)
    public static func stamp(_ record:inout Data,modified:Date?=nil,now:Date=Date()) {
        let current=UInt64(max(0,now.timeIntervalSince1970))
        var saved=modified.map{UInt64(max(0,$0.timeIntervalSince1970))} ?? current
        if saved==0 || saved>current+86400 {saved=current}
        for (offset,value) in [(timeOffsets.accessed,current),(timeOffsets.modified,saved),(timeOffsets.changed,current),(timeOffsets.created,saved)] {
            record.replaceSubrange(offset..<(offset+8),with:PairingWire.le64(value))
        }
    }
    public static func record(entry:UInt32,path:String,size:UInt64,modified:Date?=nil)throws->Data {
        let parts=path.split(separator:"/",omittingEmptySubsequences:false)
        guard parts.count==7,parts[0].isEmpty,parts[1]=="user",parts[2]=="home",
            parts[3].range(of:"^[0-9a-fA-F]{8}$",options:.regularExpression) != nil,
            parts[4]=="savedata_prospero",SaveOwner.validTitle(String(parts[5])),
            !parts[6].isEmpty,parts[6] != ".",parts[6] != "..",
            !parts[6].contains("\\"),!parts[6].utf8.contains(where:{$0<32 || $0==127}),
            parts[6].utf8.count<=240,path.utf8.count<1024,size>0 else {
            throw WorkerError.invalid("Unsafe upload destination or empty image")
        }
        var out=Data(repeating:0,count:1304)
        out.replaceSubrange(0..<4,with:DownloadWire.le32(0x35504647))
        out.replaceSubrange(4..<8,with:DownloadWire.le32(entry))
        out.replaceSubrange(32..<40,with:PairingWire.le64(size))
        out.replaceSubrange(240..<248,with:PairingWire.le64(size))
        out.replaceSubrange(272..<274,with:DownloadWire.le16(0x8180))
        out.replaceSubrange(276..<(276+path.utf8.count),with:path.utf8)
        stamp(&out,modified:modified)
        return out
    }
    public static func restoredRecord(_ original:Data,originalEntry:UInt32,entry:UInt32,path:String,size:UInt64)throws->Data {
        let record=try DownloadWire.fileRecord(original,entry:originalEntry)
        guard !record.final,record.path.lowercased()==path.lowercased() else{throw WorkerError.invalid("Original transfer path mismatch")}
        _=try self.record(entry:entry,path:path,size:size)
        var out=Data(original)
        out.replaceSubrange(4..<8,with:DownloadWire.le32(entry))
        out.replaceSubrange(32..<40,with:PairingWire.le64(size))
        out.replaceSubrange(240..<248,with:PairingWire.le64(size))
        out.replaceSubrange(276..<1300,with:Data(repeating:0,count:1024))
        out.replaceSubrange(276..<(276+path.utf8.count),with:path.utf8)
        return out
    }
    public static func validateRestoredRecord(_ data:Data,entry:UInt32,path:String,size:UInt64)throws->Bool {
        let parsed=try DownloadWire.fileRecord(data,entry:entry)
        _=try record(entry:entry,path:path,size:size)
        return !parsed.final && parsed.path==path && parsed.size==size && PairingWire.read64(data,32)==size
    }
    public static func restoredFinal(_ original:Data,originalEntry:UInt32,entry:UInt32)throws->Data {
        guard try DownloadWire.fileRecord(original,entry:originalEntry).final else{throw WorkerError.invalid("Original transfer end record missing")}
        var out=Data(original)
        out.replaceSubrange(4..<8,with:DownloadWire.le32(entry))
        return out
    }
    public static func final(entry:UInt32)->Data {
        var out=Data(repeating:0,count:1304)
        out.replaceSubrange(0..<4,with:DownloadWire.le32(0x35504647))
        out.replaceSubrange(4..<8,with:DownloadWire.le32(entry))
        out[274]=1
        return out
    }
}
