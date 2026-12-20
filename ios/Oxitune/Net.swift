import Foundation
import Network
import UIKit

/// Ağ durumu (Android'deki ConnectivityManager karşılığı).
@MainActor
final class Net {
    static let shared = Net()

    private let monitor = NWPathMonitor()
    private(set) var hasNetwork = true
    /// Wi-Fi, kablo ya da kotasız bağlantı.
    private(set) var unmetered = true
    var onLost: (() -> Void)?
    var onAvailable: (() -> Void)?

    private init() {
        monitor.pathUpdateHandler = { [weak self] path in
            let up = path.status == .satisfied
            let free = path.usesInterfaceType(.wifi) || path.usesInterfaceType(.wiredEthernet) || !path.isExpensive
            Task { @MainActor in self?.update(up, free) }
        }
        monitor.start(queue: DispatchQueue(label: "oxitune.net"))
    }

    private func update(_ up: Bool, _ free: Bool) {
        let was = hasNetwork
        hasNetwork = up
        unmetered = free
        if was && !up { onLost?() }
        // Yeni bir ağ gelince (Wi-Fi'dan mobil veriye geçiş dahil) haber ver.
        if up { onAvailable?() }
    }
}

typealias PlatformImage = UIImage

/// Kapak yükleyici: bellekte ve diskte önbellekler; sunucudaki kapakları Jellyfin kimliğiyle ister.
@MainActor
final class ImageLoader {
    static let shared = ImageLoader()

    private let cache = NSCache<NSURL, UIImage>()
    private let session: URLSession
    private var loading: [URL: Task<UIImage?, Never>] = [:]
    var authHeader: (URL) -> String? = { _ in nil }

    private init() {
        cache.countLimit = 400
        let config = URLSessionConfiguration.default
        config.urlCache = URLCache(memoryCapacity: 16 << 20, diskCapacity: 256 << 20)
        config.requestCachePolicy = .returnCacheDataElseLoad
        config.timeoutIntervalForRequest = 30
        session = URLSession(configuration: config)
    }

    func cached(_ url: URL) -> UIImage? { cache.object(forKey: url as NSURL) }

    func image(_ url: URL) async -> UIImage? {
        if let hit = cached(url) { return hit }
        if let running = loading[url] { return await running.value }
        let header = authHeader(url)
        let session = session
        let task = Task.detached(priority: .userInitiated) { () -> UIImage? in
            let data: Data?
            if url.isFileURL {
                data = try? Data(contentsOf: url)
            } else {
                var request = URLRequest(url: url)
                if let header { request.setValue(header, forHTTPHeaderField: "Authorization") }
                if let (body, response) = try? await session.data(for: request),
                   (response as? HTTPURLResponse).map({ (200..<300).contains($0.statusCode) }) ?? true {
                    data = body
                } else {
                    data = nil
                }
            }
            guard let data, let image = UIImage(data: data) else { return nil }
            return await image.byPreparingForDisplay() ?? image
        }
        loading[url] = task
        let image = await task.value
        loading[url] = nil
        if let image { cache.setObject(image, forKey: url as NSURL) }
        return image
    }
}
