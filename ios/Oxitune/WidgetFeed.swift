import CryptoKit
import UIKit
import WidgetKit

/// Çalan şarkıyı ve son albümleri widget'a aktarır; yalnızca bir şey değişince yazar ve widget'ı yeniler.
@MainActor
final class WidgetFeed {
    private var last: WidgetState?
    private var job: Task<Void, Never>?
    private var stored = Set(WidgetStore.names())

    func publish(track: Track?, playing: Bool, recent: [Playlist], api: Api) {
        job?.cancel()
        job = Task {
            // Şarkı geçişinde art arda gelen değişiklikler tek seferde yazılsın.
            try? await Task.sleep(for: .milliseconds(250))
            if Task.isCancelled { return }
            var state = WidgetState(turkish: S.t("tr", "en") == "tr")
            if let track {
                state.title = track.title
                state.artist = track.artist
                state.playing = playing
                state.cover = await cover(track.imageId, api)
            }
            for album in recent.prefix(4) {
                state.recent.append(.init(id: album.id, title: album.title, cover: await cover(album.id, api)))
            }
            if Task.isCancelled || state == last { return }
            last = state
            state.save()
            prune(keeping: Set([state.cover] + state.recent.map(\.cover)))
            WidgetCenter.shared.reloadTimelines(ofKind: WidgetState.kind)
        }
    }

    /// Oturum kapanınca widget'ta eski şarkı kalmasın.
    func clear() {
        job?.cancel()
        let state = WidgetState(turkish: S.t("tr", "en") == "tr")
        last = state
        state.save()
        prune(keeping: [])
        WidgetCenter.shared.reloadTimelines(ofKind: WidgetState.kind)
    }

    private func cover(_ id: String, _ api: Api) async -> String {
        let name = SHA256.hash(data: Data(id.utf8)).prefix(12).map { String(format: "%02x", $0) }.joined()
        if stored.contains(name) { return name }
        guard let url = api.coverUrl(id, size: 300), let image = await ImageLoader.shared.image(url) else { return "" }
        let side = CGSize(width: 180, height: 180)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let jpeg = UIGraphicsImageRenderer(size: side, format: format).jpegData(withCompressionQuality: 0.75) { _ in
            let scale = max(side.width / image.size.width, side.height / image.size.height)
            let size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
            image.draw(in: CGRect(x: (side.width - size.width) / 2, y: (side.height - size.height) / 2, width: size.width, height: size.height))
        }
        guard WidgetStore.write(name, jpeg) else { return "" }
        stored.insert(name)
        return name
    }

    private func prune(keeping names: Set<String>) {
        for name in WidgetStore.names() where name != "state" && !names.contains(name) { WidgetStore.remove(name) }
        stored.formIntersection(names)
    }
}
