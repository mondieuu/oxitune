import Foundation

/// Çevrimdışıyken yapılıp sunucuya henüz gönderilemeyenler: biten dinlemeler ve favori değişiklikleri.
/// Bağlantı gelince sırayla gönderilir; uygulama kapansa da kaybolmaz.
@MainActor
final class Outbox {
    private struct Item: Codable {
        var key = UUID()
        var kind: String // "played" | "favorite"
        var id: String
        var on: Bool?
        var at: Double? // dinlemenin bittiği an (1970'ten beri saniye)
    }

    private let api: Api
    private let prefs: Prefs
    private var items: [Item]
    private var flushing = false
    private static let limit = 2000

    init(api: Api, prefs: Prefs) {
        self.api = api
        self.prefs = prefs
        items = prefs.outbox.flatMap { try? JSONDecoder().decode([Item].self, from: $0) } ?? []
    }

    var isEmpty: Bool { items.isEmpty }

    func played(_ trackId: String) {
        items.append(Item(kind: "played", id: trackId, at: Date().timeIntervalSince1970))
        if items.count > Self.limit { items.removeFirst(items.count - Self.limit) }
        store()
    }

    /// Bekleyen ters bir değişiklik varsa ikisi birbirini götürür.
    func favorite(_ trackId: String, _ on: Bool) {
        if let i = items.firstIndex(where: { $0.kind == "favorite" && $0.id == trackId }) {
            items.remove(at: i)
        } else {
            items.append(Item(kind: "favorite", id: trackId, on: on))
        }
        store()
    }

    func clear() {
        items = []
        store()
    }

    /// Sırayla gönderir. Bağlantı koparsa durur; sunucu geçici hata verirse o öğe sonraki denemeyi bekler.
    /// Kalıcı olarak reddedilen (ör. silinmiş şarkı) atılır.
    func flush() async {
        if flushing || items.isEmpty { return }
        flushing = true
        defer { flushing = false }
        for item in items {
            do {
                if item.kind == "favorite" {
                    try await api.setFavorite(item.id, item.on ?? true)
                } else {
                    try await api.markPlayed(item.id, at: Date(timeIntervalSince1970: item.at ?? Date().timeIntervalSince1970))
                }
            } catch let e as ApiError {
                if e.code == 0 || e.code == 401 { return }
                if e.code >= 500 { continue }
            } catch {
                return
            }
            items.removeAll { $0.key == item.key }
            store()
        }
    }

    private func store() {
        prefs.outbox = items.isEmpty ? nil : try? JSONEncoder().encode(items)
    }
}
