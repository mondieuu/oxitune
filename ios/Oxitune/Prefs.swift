import Foundation
import Security

/// Uygulamanın derleme sabitleri (Android'deki BuildConfig karşılığı).
enum Build {
    static let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "3.5"
}

/// Kalıcı ayarlar: sunucu adresi ve Jellyfin oturumu. Belirteç Anahtar Zinciri'nde, gerisi UserDefaults'ta durur.
final class Prefs {
    private let sp = UserDefaults.standard
    private var cachedToken: String?
    private var tokenLoaded = false

    var token: String? {
        get {
            if !tokenLoaded {
                cachedToken = Keychain.get("jf_token")
                tokenLoaded = true
            }
            return cachedToken
        }
        set {
            cachedToken = newValue
            tokenLoaded = true
            Keychain.set("jf_token", newValue)
        }
    }

    var userId: String {
        get { sp.string(forKey: "jf_user") ?? "" }
        set { sp.set(newValue, forKey: "jf_user") }
    }

    var username: String {
        get { sp.string(forKey: "username") ?? "" }
        set { sp.set(newValue, forKey: "username") }
    }

    var server: String {
        get {
            // Gömülü bir adres yoktur: sunucuyu kullanıcı giriş ekranında yazar.
            (sp.string(forKey: "jf_server") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        }
        set { sp.set(newValue.trimmingCharacters(in: .whitespacesAndNewlines), forKey: "jf_server") }
    }

    var language: Language {
        get { Language(rawValue: sp.string(forKey: "language") ?? "") ?? .turkish }
        set { sp.set(newValue.rawValue, forKey: "language") }
    }

    var quality: Quality {
        get { Quality(rawValue: sp.string(forKey: "quality") ?? "") ?? .normal }
        set { sp.set(newValue.rawValue, forKey: "quality") }
    }

    var wifiOnly: Bool {
        get { sp.object(forKey: "wifi_only") as? Bool ?? true }
        set { sp.set(newValue, forKey: "wifi_only") }
    }

    /// Her listenin seçilen sıralaması hatırlanır.
    func sortOf(_ listId: String) -> Sort { Sort(rawValue: sp.string(forKey: "sort_\(listId)") ?? "") ?? .listOrder }

    func saveSort(_ listId: String, _ sort: Sort) { sp.set(sort.rawValue, forKey: "sort_\(listId)") }

    /// Jellyfin her cihazı bu kimlikle tanır; ilk açılışta bir kez üretilir.
    lazy var deviceId: String = {
        if let saved = sp.string(forKey: "device_id") { return saved }
        let id = UUID().uuidString.lowercased()
        sp.set(id, forKey: "device_id")
        return id
    }()
}

/// Oturum belirteci için küçük Anahtar Zinciri sarmalayıcısı.
enum Keychain {
    private static let service = "com.oxitune.app"

    private static func query(_ key: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: key]
    }

    static func get(_ key: String) -> String? {
        var q = query(key)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func set(_ key: String, _ value: String?) {
        SecItemDelete(query(key) as CFDictionary)
        guard let value else { return }
        var q = query(key)
        q[kSecValueData as String] = Data(value.utf8)
        // Ekran kilitliyken de çalma sürebilsin.
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        SecItemAdd(q as CFDictionary, nil)
    }
}
