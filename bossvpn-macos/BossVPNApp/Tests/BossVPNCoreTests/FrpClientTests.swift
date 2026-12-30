@testable import BossVPNCore
import Foundation
import Testing

@Test func frpFindsTheMacSessionWithoutReadingItsContents() throws {
    let fm = FileManager.default
    let home = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? fm.removeItem(at: home) }
    let legacy = home.appendingPathComponent(".config/frp-connect")
    try fm.createDirectory(at: legacy, withIntermediateDirectories: true)
    try Data("fixture".utf8).write(to: legacy.appendingPathComponent("session.json"))
    #expect(!FrpClient.hasSession(home: home))
    let folder = home.appendingPathComponent("Library/Application Support/frp-connect")
    try fm.createDirectory(at: folder, withIntermediateDirectories: true)
    let file = folder.appendingPathComponent("session.json")
    try Data().write(to: file)
    #expect(!FrpClient.hasSession(home: home))
    try Data("fixture".utf8).write(to: file)
    #expect(FrpClient.hasSession(home: home))
    try fm.removeItem(at: file)
    #expect(!FrpClient.hasSession(home: home))
}

@Test func frpLoginUsesStdinAndSanitizesFailures() throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: folder) }
    let fixture = folder.appendingPathComponent("frp-connect")
    let script = """
    #!/bin/sh
    IFS= read -r account
    IFS= read -r secret
    [ "$account" = 'demo' ] && [ "$secret" = 'test $ argument' ] || exit 2
    case "$*" in
      login) echo "x509: $secret" >&2; exit 1 ;;
      "login --insecure") exit 0 ;;
      *) exit 2 ;;
    esac
    """
    try script.write(to: fixture, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: fixture.path)
    let input = "test $ argument"
    do {
        try FrpClient.runLogin(in: folder, username: "demo", password: input, insecure: false)
        Issue.record("Login should reject an untrusted certificate")
    } catch {
        #expect(error.localizedDescription.contains("证书"))
        #expect(!error.localizedDescription.contains(input))
    }
    try FrpClient.runLogin(in: folder, username: "demo", password: input, insecure: true)
    #expect(throws: FrpClient.LoginError.invalidFields) {
        try FrpClient.runLogin(in: folder, username: "demo\nextra", password: input, insecure: true)
    }
}
