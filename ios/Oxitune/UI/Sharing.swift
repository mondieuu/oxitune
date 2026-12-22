import MediaPlayer
import SwiftUI
import UIKit

/// Şarkıyı ya da seçilen sözleri kart görseli olarak paylaşır. Sunucu adresi karta girmez.
@MainActor
enum Share {
    static func song(_ track: Track, cover: URL?, lines: [String] = []) {
        Task {
            var image: UIImage?
            if let cover { image = await ImageLoader.shared.image(cover) }
            let renderer = ImageRenderer(content: ShareCard(track: track, cover: image, lines: lines))
            renderer.scale = 3
            // Yanına yazı eklenmez: bazı uygulamalar yazıyla gelen görseli almıyor; ad ve sanatçı zaten kartta.
            if let card = renderer.uiImage { present([card]) }
        }
    }

    private static func present(_ items: [Any]) {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first { $0.activationState == .foregroundActive }
        guard var top = scene?.keyWindow?.rootViewController else { return }
        while let next = top.presentedViewController, !next.isBeingDismissed { top = next }
        let sheet = UIActivityViewController(activityItems: items, applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = top.view
        sheet.popoverPresentationController?.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.maxY - 40, width: 1, height: 1)
        top.present(sheet, animated: true)
    }
}

private struct ShareCard: View {
    let track: Track
    let cover: UIImage?
    let lines: [String]

    var body: some View {
        let hue = hueOf(track.album)
        VStack(alignment: .leading, spacing: 18) {
            if lines.isEmpty {
                art.frame(width: 280, height: 280).clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                names
            } else {
                HStack(spacing: 12) {
                    art.frame(width: 52, height: 52).clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                    names
                }
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                        Text(line).font(.system(size: 22, weight: .bold)).foregroundStyle(.white).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            Text("Oxitune").font(.system(size: 12, weight: .semibold)).foregroundStyle(.white.opacity(0.55))
        }
        .frame(width: 280, alignment: .leading)
        .padding(28)
        .background(LinearGradient(colors: [.hsl(hue, 0.55, 0.34), .hsl((hue + 40).truncatingRemainder(dividingBy: 360), 0.5, 0.16)], startPoint: .topLeading, endPoint: .bottomTrailing))
    }

    @ViewBuilder private var art: some View {
        if let cover {
            Image(uiImage: cover).resizable().scaledToFill()
        } else {
            ZStack {
                Color.white.opacity(0.12)
                Image(systemName: "music.note").font(.system(size: lines.isEmpty ? 80 : 22)).foregroundStyle(.white.opacity(0.8))
            }
        }
    }

    private var names: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(track.title).font(.system(size: lines.isEmpty ? 22 : 16, weight: .bold)).foregroundStyle(.white).lineLimit(2)
            Text(track.artist).font(.system(size: lines.isEmpty ? 17 : 14)).foregroundStyle(.white.opacity(0.7)).lineLimit(1)
        }
    }
}

struct LyricsShare: Identifiable {
    let id = UUID()
    let track: Track
    let cover: URL?
    let lines: [LyricLine]
}

/// Paylaşılacak söz satırlarını seçme.
struct LyricsShareSheet: View {
    @Environment(\.dismiss) private var dismiss
    let track: Track
    let cover: URL?
    let lines: [LyricLine]
    @State private var chosen: Set<Int> = []
    private static let limit = 6

    var body: some View {
        NavigationStack {
            List {
                Section(S.pickLines) {
                    ForEach(Array(lines.enumerated()).filter { !$0.element.text.isBlank }, id: \.offset) { i, line in
                        Button {
                            if chosen.contains(i) { chosen.remove(i) } else if chosen.count < Self.limit { chosen.insert(i) }
                            Haptic.tap()
                        } label: {
                            HStack {
                                Text(line.text).font(.oxi(17)).foregroundStyle(Palette.textPrimary)
                                Spacer()
                                if chosen.contains(i) { Image(systemName: "checkmark").foregroundStyle(Palette.accent) }
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(chosen.contains(i) ? .isSelected : [])
                    }
                }
            }
            .navigationTitle(S.shareLyrics)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(S.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(S.share) { Share.song(track, cover: cover, lines: chosen.sorted().map { lines[$0].text }) }.disabled(chosen.isEmpty)
                }
            }
        }
        .tint(Palette.accent)
    }
}

/// Telefonun ses düzeyi çubuğu.
struct VolumeBar: View {
    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "speaker.fill").font(.oxi(12))
            SystemVolume().frame(height: 28).accessibilityLabel(S.volume)
            Image(systemName: "speaker.wave.3.fill").font(.oxi(12))
        }
        .foregroundStyle(Palette.textSecondary)
    }
}

private struct SystemVolume: UIViewRepresentable {
    func makeUIView(context: Context) -> MPVolumeView {
        let view = MPVolumeView()
        view.tintColor = UIColor(white: 1, alpha: 0.9)
        return view
    }

    func updateUIView(_ view: MPVolumeView, context: Context) {}
}
