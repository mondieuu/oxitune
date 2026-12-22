import AVKit
import SwiftUI

// Renkler: koyu temada siyah zemin ve koyu gri yüzeyler, açık temada beyaz zemin; Apple Music tonunda kırmızı vurgu.
enum Palette {
    static let accent = Color(hex: 0xFA2D48)
    static let bg = dynamic(dark: (0x000000, 1), light: (0xFFFFFF, 1))
    static let elevated = dynamic(dark: (0x1C1C1E, 1), light: (0xF2F2F7, 1))
    static let elevated2 = dynamic(dark: (0x2C2C2E, 1), light: (0xE5E5EA, 1))
    static let fill = dynamic(dark: (0x787880, 0.24), light: (0x787880, 0.14))
    static let textPrimary = dynamic(dark: (0xFFFFFF, 1), light: (0x000000, 1))
    static let textSecondary = dynamic(dark: (0xEBEBF5, 0.6), light: (0x3C3C43, 0.6))
    static let textTertiary = dynamic(dark: (0xEBEBF5, 0.3), light: (0x3C3C43, 0.3))
    static let separator = dynamic(dark: (0x545458, 0.55), light: (0x3C3C43, 0.29))
    static let selectedTab = dynamic(dark: (0x636366, 1), light: (0xFFFFFF, 1))

    private static func dynamic(dark: (UInt32, Double), light: (UInt32, Double)) -> Color {
        Color(uiColor: UIColor { traits in
            let (hex, alpha) = traits.userInterfaceStyle == .light ? light : dark
            return UIColor(
                red: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255, alpha: CGFloat(alpha)
            )
        })
    }
}

extension Font {
    /// Uygulamanın yazı tipi: telefonun "Yazı Boyutu" ayarına uyar. Düzen bozulmasın diye büyüme %30 ile sınırlıdır.
    static func oxi(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .system(size: min(UIFontMetrics.default.scaledValue(for: size), size * 1.3), weight: weight)
    }
}

/// Ses çıkışı seçici (AirPlay, Bluetooth hoparlör, kulaklık).
struct RoutePicker: UIViewRepresentable {
    var tint = UIColor(white: 1, alpha: 0.6)

    func makeUIView(context: Context) -> AVRoutePickerView {
        let view = AVRoutePickerView()
        view.tintColor = tint
        view.activeTintColor = UIColor(Palette.accent)
        view.prioritizesVideoDevices = false
        return view
    }

    func updateUIView(_ view: AVRoutePickerView, context: Context) {}
}

extension Color {
    init(hex: UInt32, alpha: Double = 1) {
        self.init(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255, blue: Double(hex & 0xFF) / 255, opacity: alpha)
    }

    /// Android'deki Color.hsl karşılığı (SwiftUI yalnızca HSB bilir).
    static func hsl(_ hue: Double, _ saturation: Double, _ lightness: Double, alpha: Double = 1) -> Color {
        let v = lightness + saturation * min(lightness, 1 - lightness)
        let s = v == 0 ? 0 : 2 * (1 - lightness / v)
        return Color(hue: hue / 360, saturation: s, brightness: v, opacity: alpha)
    }
}

extension Animation {
    /// Geçişlerde kullanılan yumuşak yavaşlama eğrisi, 480 ms.
    static let ios = Animation.timingCurve(0.32, 0.72, 0, 1, duration: 0.48)
}

func hueOf(_ text: String) -> Double {
    var h: UInt64 = 0
    for unit in text.utf16 { h = (h &* 31 &+ UInt64(unit)) & 0xFFFF_FFFF }
    return Double(h % 360)
}

func formatTime(_ seconds: Double) -> String {
    let s = seconds.isNaN || seconds < 0 ? 0 : Int(seconds)
    return "\(s / 60):" + String(format: "%02d", s % 60)
}

/// Basınca hafifçe küçülen dokunma tepkisi.
struct Bounce: ButtonStyle {
    var scale = 0.96

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? scale : 1)
            .animation(.spring(response: 0.3, dampingFraction: 0.6), value: configuration.isPressed)
    }
}

/// Önbellekli kapak görseli; yüklenince yumuşakça belirir.
struct RemoteImage: View {
    let url: URL?
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            if let image {
                Image(uiImage: image).resizable().scaledToFill().transition(.opacity)
            }
        }
        .task(id: url) {
            guard let url else {
                image = nil
                return
            }
            if let hit = ImageLoader.shared.cached(url) {
                image = hit
                return
            }
            image = nil
            let loaded = await ImageLoader.shared.image(url)
            if Task.isCancelled { return }
            withAnimation(.easeOut(duration: 0.25)) { image = loaded }
        }
    }
}

/// Kapak: isimden üretilen renk geçişi her zaman görünür; gerçek kapak varsa üstüne yumuşakça belirir.
struct Artwork: View {
    let url: URL?
    let seed: String
    var corner: CGFloat = 10
    var symbol = "music.note"

    var body: some View {
        let hue = hueOf(seed)
        Color.clear
            .aspectRatio(1, contentMode: .fit)
            .background(LinearGradient(
                colors: [.hsl(hue, 0.62, 0.46), .hsl((hue + 36).truncatingRemainder(dividingBy: 360), 0.58, 0.24)],
                startPoint: .topLeading, endPoint: .bottomTrailing
            ))
            .overlay {
                GeometryReader { geo in
                    Image(systemName: symbol)
                        .resizable().scaledToFit()
                        .foregroundStyle(.white.opacity(0.85))
                        .frame(width: geo.size.width * 0.42, height: geo.size.height * 0.42)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .overlay { RemoteImage(url: url) }
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
    }
}

/// Tür kapağı: o türden dört parçanın kapağı yan yana; dörtten azsa tek kapak.
struct GenreArtwork: View {
    let urls: [URL?]
    let seed: String
    var corner: CGFloat = 10

    var body: some View {
        if urls.count < 4 {
            Artwork(url: urls.first ?? nil, seed: seed, corner: corner)
        } else {
            VStack(spacing: 0) {
                ForEach(0..<2, id: \.self) { row in
                    HStack(spacing: 0) {
                        ForEach(0..<2, id: \.self) { column in
                            let url = urls[row * 2 + column]
                            Artwork(url: url, seed: url?.absoluteString ?? seed, corner: 0)
                        }
                    }
                }
            }
            .aspectRatio(1, contentMode: .fit)
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
        }
    }
}

/// Çalan parçanın yanında hareket eden çubuklar.
struct PlayingBars: View {
    let animate: Bool

    var body: some View {
        TimelineView(.animation(paused: !animate)) { context in
            let t = context.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.8) / 0.9
            let p = animate ? (t <= 1 ? t : 2 - t) : 0.35
            Canvas { ctx, size in
                let bar = size.width / 5
                let heights = [0.35 + 0.65 * p, 1 - 0.6 * p, 0.5 + 0.5 * (1 - p)]
                for (i, h) in heights.enumerated() {
                    let height = size.height * h
                    let rect = CGRect(x: CGFloat(i) * bar * 2, y: size.height - height, width: bar, height: height)
                    ctx.fill(Path(roundedRect: rect, cornerRadius: bar / 2), with: .color(Palette.accent))
                }
            }
        }
        .frame(width: 14, height: 14)
    }
}

struct Hairline: View {
    var body: some View { Palette.separator.frame(height: 0.5) }
}

struct TrackRow<Trailing: View>: View {
    let index: Int
    let track: Track
    let subtitle: String
    let playing: Bool
    let animate: Bool
    let showDivider: Bool
    var coverUrl: URL?? = nil // verilirse sıra numarası yerine kapak görünür
    var downloaded = false
    var onMore: (() -> Void)?
    @ViewBuilder var trailing: () -> Trailing // satırın en sağı; ⋯ varsa ondan önce durur
    let onClick: () -> Void

    private var hasCover: Bool { coverUrl != nil }

    var body: some View {
        VStack(spacing: 0) {
            if showDivider { Hairline().padding(.leading, hasCover ? 58 : 40) }
            HStack(spacing: 0) {
                Button(action: onClick) {
                    HStack(spacing: 0) {
                        ZStack {
                            if let coverUrl {
                                Artwork(url: coverUrl, seed: track.title, corner: 6)
                                if playing {
                                    RoundedRectangle(cornerRadius: 6, style: .continuous).fill(.black.opacity(0.6))
                                    PlayingBars(animate: animate)
                                }
                            } else if playing {
                                PlayingBars(animate: animate)
                            } else {
                                Text("\(index + 1)").font(.oxi(16)).foregroundStyle(Palette.textSecondary)
                            }
                        }
                        .frame(width: hasCover ? 46 : 28, height: hasCover ? 46 : nil)
                        Spacer().frame(width: 12)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(track.title)
                                .font(.oxi(17))
                                .foregroundStyle(playing ? Palette.accent : Palette.textPrimary)
                                .lineLimit(1)
                            HStack(spacing: 4) {
                                if downloaded {
                                    Image(systemName: "checkmark.circle.fill").font(.oxi(12)).foregroundStyle(Palette.accent)
                                        .accessibilityLabel(S.downloaded)
                                }
                                Text(subtitle).font(.oxi(13)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        Spacer().frame(width: 12)
                        Text(formatTime(track.duration)).font(.oxi(15)).foregroundStyle(Palette.textSecondary).monospacedDigit()
                        trailing()
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(Bounce(scale: 0.98))
                if let onMore {
                    Button(action: onMore) {
                        Image(systemName: "ellipsis")
                            .font(.oxi(18, weight: .semibold))
                            .foregroundStyle(Palette.textSecondary)
                            .frame(width: 40, height: 40)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(S.options)
                }
            }
            .padding(.vertical, 8)
            .frame(minHeight: 56)
        }
    }
}

extension TrackRow where Trailing == EmptyView {
    init(index: Int, track: Track, subtitle: String, playing: Bool, animate: Bool, showDivider: Bool,
         coverUrl: URL?? = nil, downloaded: Bool = false, onMore: (() -> Void)? = nil, onClick: @escaping () -> Void) {
        self.init(index: index, track: track, subtitle: subtitle, playing: playing, animate: animate, showDivider: showDivider,
                  coverUrl: coverUrl, downloaded: downloaded, onMore: onMore, trailing: { EmptyView() }, onClick: onClick)
    }
}

struct EmptyText: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.oxi(16))
            .lineSpacing(5)
            .foregroundStyle(Palette.textSecondary)
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
            .padding(.horizontal, 16)
            .padding(.vertical, 56)
    }
}

extension View {
    func largeTitle() -> some View {
        font(.oxi(34, weight: .bold)).tracking(-0.5).foregroundStyle(Palette.textPrimary)
    }
}

/// Arama kutusu.
struct SearchField: View {
    let value: String
    var autoFocus = false
    var hint = S.searchHint
    var onFocus: ((Bool) -> Void)?
    var onSubmit: (() -> Void)?
    let onChange: (String) -> Void
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass").font(.oxi(17)).foregroundStyle(Palette.textSecondary)
            TextField("", text: Binding(get: { value }, set: onChange), prompt: Text(hint).foregroundStyle(Palette.textSecondary))
                .font(.oxi(17))
                .foregroundStyle(Palette.textPrimary)
                .tint(Palette.accent)
                .autocorrectionDisabled()
                .textInputAutocapitalization(.never)
                .submitLabel(.search)
                .focused($focused)
                .onSubmit {
                    focused = false
                    onSubmit?()
                }
            if !value.isEmpty {
                Button { onChange("") } label: {
                    Image(systemName: "xmark.circle.fill").font(.oxi(17)).foregroundStyle(Palette.textSecondary)
                        .frame(width: 28, height: 28)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(S.clear)
            }
        }
        .padding(.horizontal, 10)
        .frame(height: 40)
        .background(Palette.fill, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
        .onAppear { if autoFocus { focused = true } }
        .onChange(of: focused) { _, now in onFocus?(now) }
    }
}

/// Sekme çubuğu (bölmeli denetim görünümünde).
struct TabBar: View {
    let selected: Tab
    var tabs: [Tab] = Tab.allCases
    let onSelect: (Tab) -> Void

    var body: some View {
        HStack(spacing: 0) {
            ForEach(tabs, id: \.self) { tab in
                Button { onSelect(tab) } label: {
                    Text(S.tab(tab))
                        .font(.oxi(14, weight: tab == selected ? .semibold : .regular))
                        .foregroundStyle(Palette.textPrimary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.8)
                        .frame(maxWidth: .infinity)
                        .frame(height: 34)
                        .background(tab == selected ? Palette.selectedTab : .clear, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(3)
        .background(Palette.fill, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
    }
}

/// Ana ekranın sekmeleri: yana kaydırılan düğmeler; seçili olan görünür yerde tutulur.
struct ChipBar: View {
    let selected: Tab
    let onSelect: (Tab) -> Void

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(Tab.allCases, id: \.self) { tab in
                        Button {
                            Haptic.tap()
                            onSelect(tab)
                        } label: {
                            Text(S.tab(tab))
                                .font(.oxi(15, weight: .medium))
                                .foregroundStyle(tab == selected ? .white : Palette.textPrimary)
                                .padding(.horizontal, 15)
                                .frame(height: 36)
                                .background(tab == selected ? Palette.accent : Palette.fill, in: Capsule())
                                .contentShape(Capsule())
                        }
                        .buttonStyle(Bounce(scale: 0.94))
                        .accessibilityAddTraits(tab == selected ? .isSelected : [])
                        .id(tab)
                    }
                }
                .padding(.horizontal, 20)
            }
            .padding(.horizontal, -20)
            .onAppear { proxy.scrollTo(selected, anchor: .center) }
            .onChange(of: selected) { _, now in withAnimation { proxy.scrollTo(now, anchor: .center) } }
        }
    }
}

/// Vurgu renginde yazılı, gri zeminli geniş düğme.
struct TintedButton: View {
    let text: String
    let icon: String
    var enabled = true
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            HStack(spacing: 6) {
                Image(systemName: icon).font(.oxi(17, weight: .semibold))
                Text(text).font(.oxi(17, weight: .semibold)).lineLimit(1)
            }
            .foregroundStyle(Palette.accent.opacity(enabled ? 1 : 0.35))
            .frame(maxWidth: .infinity)
            .frame(height: 48)
            .background(Palette.fill, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .buttonStyle(Bounce(scale: 0.96))
        .disabled(!enabled)
    }
}

/// Üst çubuktaki geri düğmesi.
struct BackButton: View {
    let title: String
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            HStack(spacing: 3) {
                Image(systemName: "chevron.left").font(.oxi(20, weight: .semibold))
                Text(title).font(.oxi(17)).lineLimit(1)
            }
            .foregroundStyle(Palette.accent)
            .frame(height: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(Bounce(scale: 0.94))
    }
}

/// Üst çubuktaki simge düğmesi.
struct NavIcon: View {
    let icon: String
    let label: String
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            Image(systemName: icon).font(.oxi(20, weight: .medium)).foregroundStyle(Palette.accent)
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(Bounce(scale: 0.88))
        .accessibilityLabel(label)
    }
}

/// Alttan açılan sayfaların ortak görünümü.
extension View {
    func oxituneSheet() -> some View {
        presentationDetents([.medium, .large])
            .presentationDragIndicator(.visible)
            .presentationBackground(Palette.elevated)
    }

    /// Ad sorma penceresi: yeni liste, yeniden adlandırma.
    func nameDialog(isPresented: Binding<Bool>, title: String? = nil, confirm: String? = nil, hint: String? = nil, initial: String = "", onConfirm: @escaping (String) -> Void) -> some View {
        modifier(NameDialog(isPresented: isPresented, title: title, confirm: confirm, hint: hint, initial: initial, onConfirm: onConfirm))
    }

    /// Sol kenardan sağa çekerek geri dönme.
    func edgeSwipeBack(_ action: @escaping () -> Void) -> some View {
        overlay(alignment: .leading) {
            Color.clear
                .frame(width: 18)
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 12).onEnded { value in
                    if value.translation.width > 70 && abs(value.translation.height) < 80 { action() }
                })
        }
    }
}

private struct NameDialog: ViewModifier {
    @Binding var isPresented: Bool
    let title: String?
    let confirm: String?
    let hint: String?
    let initial: String
    let onConfirm: (String) -> Void
    @State private var name = ""

    func body(content: Content) -> some View {
        content
            .onChange(of: isPresented) { _, shown in if shown { name = initial } }
            .alert(title ?? S.newPlaylistTitle, isPresented: $isPresented) {
                TextField(hint ?? S.playlistName, text: $name).textInputAutocapitalization(.sentences)
                Button(S.cancel, role: .cancel) {}
                Button(confirm ?? S.create) {
                    if !name.isBlank { onConfirm(name) }
                }
            }
    }
}
