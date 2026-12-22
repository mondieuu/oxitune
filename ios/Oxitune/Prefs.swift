import Foundation
import Security

/// Uygulamanın derleme sabitleri (Android'deki BuildConfig karşılığı).
enum Build {
    static let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "3.5"
}

enum Theme: String, CaseIterable { case system = "System", dark = "Dark", light = "Light" }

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

    /// Mobil veride akış kalitesi (Wi-Fi'da her zaman orijinal).
    var streamQuality: Quality {
        get { Quality(rawValue: sp.string(forKey: "stream_quality") ?? "") ?? .original }
        set { sp.set(newValue.rawValue, forKey: "stream_quality") }
    }

    var normalize: Bool {
        get { sp.object(forKey: "normalize") as? Bool ?? true }
        set { sp.set(newValue, forKey: "normalize") }
    }

    var theme: Theme {
        get { Theme(rawValue: sp.string(forKey: "theme") ?? "") ?? .dark }
        set { sp.set(newValue.rawValue, forKey: "theme") }
    }

    /// Kaldığı yerden devam için saklanan sıra ve konum.
    var resumeQueue: Data? {
        get { sp.data(forKey: "resume_queue") }
        set { sp.set(newValue, forKey: "resume_queue") }
    }

    var resumePoint: [String: Double] {
        get { sp.dictionary(forKey: "resume_point") as? [String: Double] ?? [:] }
        set { sp.set(newValue, forKey: "resume_point") }
    }

    /// Sunucuya gönderilmeyi bekleyen dinlemeler ve favori değişiklikleri.
    var outbox: Data? {
        get { sp.data(forKey: "outbox") }
        set { sp.set(newValue, forKey: "outbox") }
    }

    func strings(_ key: String) -> [String] { sp.stringArray(forKey: key) ?? [] }
    func setStrings(_ key: String, _ value: [String]) { sp.set(value, forKey: key) }

    /// Kullanıcıya özel, telefonda tutulan kayıtlar (akıllı listeler, klasörler). Çıkış yapılınca silinmez, hesaba dönünce geri gelir.
    func load<T: Decodable>(_ key: String, _ type: T.Type) -> T? {
        sp.data(forKey: "\(key)_\(userId)").flatMap { try? JSONDecoder().decode(type, from: $0) }
    }

    func save<T: Encodable>(_ key: String, _ value: T) {
        if let data = try? JSONEncoder().encode(value) { sp.set(data, forKey: "\(key)_\(userId)") }
    }

    var haptics: Bool {
        get { sp.object(forKey: "haptics") as? Bool ?? true }
        set { sp.set(newValue, forKey: "haptics") }
    }

    /// Son bilinen favoriler; çevrimdışıyken kalpler buradan dolar.
    var favoriteIds: [String] {
        get { sp.stringArray(forKey: "favorite_ids") ?? [] }
        set { sp.set(newValue, forKey: "favorite_ids") }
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
