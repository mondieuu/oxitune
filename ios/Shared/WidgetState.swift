import AppIntents
import Foundation
import Security

/// Uygulamanın widget'a bıraktığı bilgi: çalan şarkı ve son çalınan albümler. Ortak depoda durur (WidgetStore).
/// Sunucu adresi ve oturum bilgisi buraya yazılmaz; kapakların küçük birer kopyası konur.
struct WidgetState: Codable, Equatable {
    struct Item: Codable, Equatable, Identifiable {
        var id: String
        var title: String
        var cover: String // depodaki adı; yoksa boş
    }

    var title = ""
    var artist = ""
    var cover = ""
    var playing = false
    var recent: [Item] = []
    var turkish = true

    static let kind = "OxituneNowPlaying"

    static func load() -> WidgetState {
        guard let data = WidgetStore.read("state"), let state = try? JSONDecoder().decode(WidgetState.self, from: data) else { return WidgetState() }
        return state
    }

    func save() {
        if let data = try? JSONEncoder().encode(self) { WidgetStore.write("state", data) }
    }
}

/// Uygulama ile widget'ın ortak deposu. App Group yerine ortak Anahtar Zinciri grubu kullanılır:
/// App Group'un Apple hesabına ayrıca kaydedilmesi gerekir, bu ise ücretsiz hesapla bile ek adım istemez.
/// Oturum belirteci bu grupta değildir; widget onu okuyamaz.
enum WidgetStore {
    private static var base: [CFString: Any]? {
        guard let group = Bundle.main.object(forInfoDictionaryKey: "OxituneShared") as? String else { return nil }
        return [kSecClass: kSecClassGenericPassword, kSecAttrService: "OxituneWidget", kSecAttrAccessGroup: group]
    }

    static func read(_ name: String) -> Data? {
        guard var query = base, !name.isEmpty else { return nil }
        query[kSecAttrAccount] = name
        query[kSecReturnData] = true
        var found: CFTypeRef?
        return SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess ? found as? Data : nil
    }

    @discardableResult
    static func write(_ name: String, _ data: Data) -> Bool {
        guard var query = base else { return false }
        query[kSecAttrAccount] = name
        // Kilit ekranındaki widget telefon kilitliyken de okuyabilsin; yedekle başka cihaza taşınmasın.
        let values: [CFString: Any] = [kSecValueData: data, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]
        let status = SecItemUpdate(query as CFDictionary, values as CFDictionary)
        if status != errSecItemNotFound { return status == errSecSuccess }
        return SecItemAdd(query.merging(values) { $1 } as CFDictionary, nil) == errSecSuccess
    }

    static func names() -> [String] {
        guard var query = base else { return [] }
        query[kSecMatchLimit] = kSecMatchLimitAll
        query[kSecReturnAttributes] = true
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let items = found as? [[CFString: Any]] else { return [] }
        return items.compactMap { $0[kSecAttrAccount] as? String }
    }

    static func remove(_ name: String) {
        guard var query = base else { return }
        query[kSecAttrAccount] = name
        SecItemDelete(query as CFDictionary)
    }
}

/// Widget düğmeleri. Ses denetimi olduğu için sistem bunları uygulamanın kendi sürecinde çalıştırır.
enum PlaybackBridge {
    enum Command { case toggle, next }
    @MainActor static var handler: ((Command) async -> Void)?
}

struct TogglePlaybackIntent: AudioPlaybackIntent {
    static let title: LocalizedStringResource = "Oxitune: Çal / Duraklat"
    static let isDiscoverable = false

    func perform() async throws -> some IntentResult {
        await PlaybackBridge.handler?(.toggle)
        return .result()
    }
}

struct NextTrackIntent: AudioPlaybackIntent {
    static let title: LocalizedStringResource = "Oxitune: Sonraki"
    static let isDiscoverable = false

    func perform() async throws -> some IntentResult {
        await PlaybackBridge.handler?(.next)
        return .result()
    }
}
