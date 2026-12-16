import Foundation

/// Native console-transfer allocation ceiling. Hosted processing and the
/// archive overhead may reduce the usable image size.
public enum ConsoleTransferLimits {
    public static let maxEntryBytes: UInt64 = 1024 * 1024 * 1024

    public static func supportsEntry(_ size: Int64) -> Bool {
        size > 0 && UInt64(size) <= maxEntryBytes
    }

    public static func fitsAggregate(total: UInt64, adding size: UInt64) -> Bool {
        total <= maxEntryBytes && size > 0 && size <= maxEntryBytes - total
    }
}
