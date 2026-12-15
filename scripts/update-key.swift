import CryptoKit
import Foundation
import Security

let service = "local.batchdiff.app.sparkle"
let account = "ed25519"

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func decode(_ encoded: String, count: Int) -> Data? {
    guard let data = Data(base64Encoded: encoded), data.count == count,
          data.base64EncodedString() == encoded else {
        return nil
    }
    return data
}

func signingKey(create: Bool, privateKeyStdin: Bool = false) throws -> Curve25519.Signing.PrivateKey {
    if privateKeyStdin {
        let encoded = String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8)?
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard let encoded, let seed = decode(encoded, count: 32) else {
            fail("Standard input must contain a base64-encoded 32-byte Ed25519 seed.")
        }
        return try Curve25519.Signing.PrivateKey(rawRepresentation: seed)
    }
    let query: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: service,
        kSecAttrAccount as String: account,
        kSecReturnData as String: true,
        kSecMatchLimit as String: kSecMatchLimitOne,
    ]
    var result: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &result)
    if status == errSecSuccess {
        guard let seed = result as? Data, seed.count == 32 else {
            fail("The BatchDiff update signing record has an invalid seed.")
        }
        return try Curve25519.Signing.PrivateKey(rawRepresentation: seed)
    }
    guard status == errSecItemNotFound, create else {
        fail("Cannot read the BatchDiff update signing key from Keychain (OSStatus \(status)).")
    }
    let key = Curve25519.Signing.PrivateKey()
    let attributes: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: service,
        kSecAttrAccount as String: account,
        kSecAttrLabel as String: "BatchDiff Update Signing Key",
        kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
        kSecValueData as String: key.rawRepresentation,
    ]
    let added = SecItemAdd(attributes as CFDictionary, nil)
    if added == errSecDuplicateItem {
        return try signingKey(create: false)
    }
    guard added == errSecSuccess else {
        fail("Cannot save the BatchDiff update signing key in Keychain (OSStatus \(added)).")
    }
    return key
}

let arguments = CommandLine.arguments

do {
    switch arguments.dropFirst().first {
    case "public" where arguments.count == 2:
        print(try signingKey(create: true).publicKey.rawRepresentation.base64EncodedString())
    case "public" where arguments.count == 3 && arguments[2] == "--existing":
        print(try signingKey(create: false).publicKey.rawRepresentation.base64EncodedString())
    case "public" where arguments.count == 3 && arguments[2] == "--private-key-stdin":
        print(try signingKey(create: false, privateKeyStdin: true).publicKey.rawRepresentation.base64EncodedString())
    case "sign" where arguments.count == 3 || (arguments.count == 4 && arguments[3] == "--private-key-stdin"):
        let archive = try Data(contentsOf: URL(fileURLWithPath: arguments[2]), options: .mappedIfSafe)
        print(try signingKey(create: false, privateKeyStdin: arguments.count == 4).signature(for: archive).base64EncodedString())
    case "verify" where arguments.count == 5:
        guard let signature = decode(arguments[3], count: 64),
              let publicBytes = decode(arguments[4], count: 32) else {
            fail("Expected a base64-encoded 64-byte signature and 32-byte public key.")
        }
        let key = try Curve25519.Signing.PublicKey(rawRepresentation: publicBytes)
        let archive = try Data(contentsOf: URL(fileURLWithPath: arguments[2]), options: .mappedIfSafe)
        guard key.isValidSignature(signature, for: archive) else {
            fail("Update signature does not match the bundled public key.")
        }
        print("Update signature verified.")
    default:
        fail("Usage: swift scripts/update-key.swift public [--existing|--private-key-stdin] | sign ARCHIVE [--private-key-stdin] | verify ARCHIVE SIGNATURE PUBLIC_KEY")
    }
} catch {
    fail("Update signing failed: \(error.localizedDescription)")
}
