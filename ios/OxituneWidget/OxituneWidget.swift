import SwiftUI
import WidgetKit

@main
struct OxituneWidgets: WidgetBundle {
    var body: some Widget { NowPlayingWidget() }
}

private struct Entry: TimelineEntry {
    let date: Date
    let state: WidgetState
}

private struct Provider: TimelineProvider {
    func placeholder(in context: Context) -> Entry { Entry(date: .now, state: WidgetState(title: "Oxitune", artist: "")) }
    func getSnapshot(in context: Context, completion: @escaping (Entry) -> Void) { completion(Entry(date: .now, state: .load())) }
    // Zamanla değişen bir şey yok; uygulama şarkı değişince widget'ı kendisi yeniler.
    func getTimeline(in context: Context, completion: @escaping (Timeline<Entry>) -> Void) {
        completion(Timeline(entries: [Entry(date: .now, state: .load())], policy: .never))
    }
}

struct NowPlayingWidget: Widget {
    private var turkish: Bool { WidgetState.load().turkish }

    var body: some WidgetConfiguration {
        StaticConfiguration(kind: WidgetState.kind, provider: Provider()) { WidgetView(state: $0.state) }
            .configurationDisplayName("Oxitune")
            .description(turkish ? "Çalan şarkı ve son çalınan albümler." : "Now playing and recent albums.")
            .supportedFamilies([.systemSmall, .systemMedium, .accessoryRectangular])
    }
}

private let accent = Color(red: 0.98, green: 0.176, blue: 0.282)

private struct WidgetView: View {
    @Environment(\.widgetFamily) private var family
    let state: WidgetState

    var body: some View {
        switch family {
        case .accessoryRectangular: lockScreen
        case .systemMedium: medium
        default: small
        }
    }

    private var empty: Bool { state.title.isEmpty }

    private var small: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top) {
                Cover(name: state.cover, corner: 10).frame(width: 64, height: 64)
                Spacer()
                if !empty { playButton }
            }
            Spacer(minLength: 6)
            names
        }
        .containerBackground(.background, for: .widget)
        .widgetURL(URL(string: empty ? "oxitune://home" : "oxitune://now"))
    }

    private var medium: some View {
        HStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 0) {
                Link(destination: URL(string: empty ? "oxitune://home" : "oxitune://now")!) {
                    Cover(name: state.cover, corner: 10).frame(width: 60, height: 60)
                }
                Spacer(minLength: 6)
                names
                if !empty {
                    HStack(spacing: 8) {
                        playButton
                        Button(intent: NextTrackIntent()) { ControlIcon(name: "forward.fill") }.buttonStyle(.plain)
                            .accessibilityLabel(state.turkish ? "Sonraki" : "Next")
                    }
                    .padding(.top, 6)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if !state.recent.isEmpty {
                LazyVGrid(columns: [GridItem(.fixed(60), spacing: 8), GridItem(.fixed(60))], spacing: 8) {
                    ForEach(state.recent.prefix(4)) { item in
                        Link(destination: link(item)) { Cover(name: item.cover, corner: 9).frame(width: 60, height: 60) }
                            .accessibilityLabel(item.title)
                    }
                }
                .frame(width: 128)
            }
        }
        .containerBackground(.background, for: .widget)
    }

    private var lockScreen: some View {
        VStack(alignment: .leading, spacing: 1) {
            Label(empty ? "Oxitune" : state.title, systemImage: state.playing ? "waveform" : "music.note").font(.headline).lineLimit(1)
            Text(empty ? idle : state.artist).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .containerBackground(.clear, for: .widget)
        .widgetURL(URL(string: "oxitune://now"))
    }

    private var idle: String { state.turkish ? "Çalan bir şey yok" : "Nothing playing" }

    private var names: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(empty ? "Oxitune" : state.title).font(.system(size: 14, weight: .semibold)).lineLimit(1)
            Text(empty ? idle : state.artist).font(.system(size: 12)).foregroundStyle(.secondary).lineLimit(1)
        }
    }

    private var playButton: some View {
        Button(intent: TogglePlaybackIntent()) { ControlIcon(name: state.playing ? "pause.fill" : "play.fill") }
            .buttonStyle(.plain)
            .accessibilityLabel(state.turkish ? "Çal / Duraklat" : "Play / Pause")
    }

    private func link(_ item: WidgetState.Item) -> URL {
        var parts = URLComponents()
        parts.scheme = "oxitune"
        parts.host = "album"
        parts.queryItems = [URLQueryItem(name: "id", value: item.id)]
        return parts.url!
    }
}

private struct ControlIcon: View {
    let name: String

    var body: some View {
        Image(systemName: name).font(.system(size: 14, weight: .semibold)).foregroundStyle(accent)
            .frame(width: 34, height: 34)
            .background(accent.opacity(0.15), in: Circle())
    }
}

private struct Cover: View {
    let name: String
    let corner: CGFloat

    var body: some View {
        ZStack {
            LinearGradient(colors: [accent, accent.opacity(0.55)], startPoint: .topLeading, endPoint: .bottomTrailing)
            if let data = WidgetStore.read(name), let image = UIImage(data: data) {
                Image(uiImage: image).resizable().scaledToFill()
            } else {
                Image(systemName: "music.note").font(.system(size: 22, weight: .semibold)).foregroundStyle(.white)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
    }
}
