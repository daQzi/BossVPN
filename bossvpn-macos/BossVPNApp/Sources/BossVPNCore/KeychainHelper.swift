import Foundation
import Security

public enum KeychainHelper {
    public static let defaultService = "com.bossvpn.vpn"

    public static func accountName(profileId: String, username: String) -> String {
        "\(profileId):\(username)"
    }

    public static func hexEncode(_ string: String) -> String {
        string.utf8.map { String(format: "%02x", $0) }.joined()
    }

    private static func hexDecode(_ hex: String) -> String? {
        let trimmed = hex.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed.count.isMultiple(of: 2) else { return nil }
        var bytes: [UInt8] = []
        bytes.reserveCapacity(trimmed.count / 2)
        var idx = trimmed.startIndex
        while idx < trimmed.endIndex {
            let next = trimmed.index(idx, offsetBy: 2)
            guard let byte = UInt8(trimmed[idx..<next], radix: 16) else { return nil }
            bytes.append(byte)
            idx = next
        }
        return String(bytes: bytes, encoding: .utf8)
    }

    private static func runSecurity(_ arguments: [String]) -> (Int32, String) {
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/security")
        proc.arguments = arguments
        let outPipe = Pipe()
        let errPipe = Pipe()
        proc.standardOutput = outPipe
        proc.standardError = errPipe
        do {
            try proc.run()
            proc.waitUntilExit()
            let data = outPipe.fileHandleForReading.readDataToEndOfFile()
            let out = String(data: data, encoding: .utf8) ?? ""
            return (proc.terminationStatus, out)
        } catch {
            return (1, "")
        }
    }

    public static func readPassword(service: String = defaultService, account: String) -> String? {
        // Primary: Apple-signed /usr/bin/security (shared seamlessly with bossvpn CLI across ad-hoc rebuilds)
        let (status, output) = runSecurity([
            "find-generic-password",
            "-s", service,
            "-a", account,
            "-w"
        ])
        if status == 0 {
            let stripped = output.trimmingCharacters(in: CharacterSet(charactersIn: "\r\n"))
            if !stripped.isEmpty {
                // `security -w` emits hex when value contains non-ASCII or control bytes; keep literal UTF-8 otherwise
                if stripped.allSatisfy({ $0.isHexDigit }), stripped.count >= 4, let decoded = hexDecode(stripped), decoded.contains(where: { !$0.isASCII }) {
                    return decoded
                }
                return stripped
            }
        }

        // Fallback: read legacy SecItem entries written before switching to /usr/bin/security
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne
        ]
        var result: AnyObject?
        let secStatus = SecItemCopyMatching(query as CFDictionary, &result)
        guard secStatus == errSecSuccess, let data = result as? Data else {
            return nil
        }
        return String(data: data, encoding: .utf8)
    }

    @discardableResult
    public static func savePassword(
        service: String = defaultService,
        account: String,
        password: String
    ) -> Bool {
        let hex = hexEncode(password)
        let (status, _) = runSecurity([
            "add-generic-password",
            "-U",
            "-s", service,
            "-a", account,
            "-X", hex
        ])
        return status == 0
    }

    public static func deletePassword(service: String = defaultService, account: String) {
        _ = runSecurity([
            "delete-generic-password",
            "-s", service,
            "-a", account
        ])
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account
        ]
        SecItemDelete(query as CFDictionary)
    }
}
