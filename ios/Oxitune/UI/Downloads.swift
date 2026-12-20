import SwiftUI

/// Listenin sağ üstündeki indirme düğmesi: ok → ilerleme halkası → onay işareti.
struct DownloadButton: View {
    @Environment(AppModel.self) private var vm
    let list: Playlist
    let tracks: [Track]
    @State private var choosing = false
    @State private var removing = false

    var body: some View {
        let offline = vm.offline
        let saved = offline.saved(list.id)
        if saved != nil || !(offline.isOffline || tracks.isEmpty) {
            let done = saved?.trackIds.filter(offline.done.contains).count ?? 0
            let total = saved?.trackIds.count ?? 0
            Button {
                if saved == nil { choosing = true } else { removing = true }
            } label: {
                ZStack {
                    if saved == nil {
                        Image(systemName: "arrow.down.circle").font(.system(size: 21, weight: .medium))
                            .accessibilityLabel(S.download)
                    } else if done >= total {
                        Image(systemName: "checkmark.circle.fill").font(.system(size: 21, weight: .medium))
                            .accessibilityLabel(S.downloaded)
                    } else {
                        Circle().stroke(Palette.fill, lineWidth: 2.5)
                            .frame(width: 24, height: 24)
                        Circle().trim(from: 0, to: CGFloat(done) / CGFloat(max(total, 1)))
                            .stroke(Palette.accent, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                            .frame(width: 24, height: 24)
                        Image(systemName: "arrow.down").font(.system(size: 10, weight: .bold))
                            .accessibilityLabel(S.downloading(done, total))
                    }
                }
                .foregroundStyle(Palette.accent)
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(Bounce(scale: 0.88))
            .sheet(isPresented: $choosing) {
                var seen = Set<String>()
                let seconds = tracks.filter { seen.insert($0.id).inserted }.reduce(0) { $0 + $1.duration }
                QualitySheet(selected: vm.quality, seconds: seconds) { quality in
                    choosing = false
                    vm.download(list, tracks, quality)
                }
            }
            .alert(S.removeDownloadTitle, isPresented: $removing) {
                Button(S.cancel, role: .cancel) {}
                Button(S.remove, role: .destructive) { vm.removeDownload(list) }
            } message: {
                Text(S.removeDownloadText)
            }
        }
    }
}

/// Liste adının altındaki durum satırı.
struct DownloadStatus: View {
    @Environment(AppModel.self) private var vm
    let listId: String

    var body: some View {
        let offline = vm.offline
        if let saved = offline.saved(listId) {
            let total = saved.trackIds.count
            let done = saved.trackIds.filter(offline.done.contains).count
            let failed = saved.trackIds.filter(offline.failed.contains).count
            let text: String = {
                if done >= total { return "\(S.downloaded) · \(S.quality(saved.quality))" }
                if offline.noSpace { return S.noSpace }
                if done + failed >= total { return S.someFailed(failed) }
                if offline.isOffline || offline.running { return S.downloading(done, total) }
                if !offline.canDownload() { return S.waitingWifi(done, total) }
                return S.downloading(done, total)
            }()
            let retry = done < total && (offline.noSpace || done + failed >= total) && !offline.isOffline
            if retry {
                Button { vm.retryDownloads() } label: {
                    Text(text).font(.system(size: 13)).foregroundStyle(Palette.accent)
                }
                .buttonStyle(.plain)
                .padding(.top, 4)
            } else {
                Text(text).font(.system(size: 13)).foregroundStyle(Palette.textSecondary).padding(.top, 4)
            }
        }
    }
}

private struct QualitySheet: View {
    let selected: Quality
    let seconds: Double
    let onSelect: (Quality) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text(S.downloadQuality).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.textPrimary)
                    .padding(.horizontal, 20)
                Text(S.downloadHint).font(.system(size: 13)).foregroundStyle(Palette.textSecondary)
                    .padding(.horizontal, 20)
                    .padding(.vertical, 4)
                Spacer().frame(height: 8)
                ForEach(Quality.allCases, id: \.self) { quality in
                    Button { onSelect(quality) } label: {
                        HStack(spacing: 0) {
                            Text(S.quality(quality)).font(.system(size: 17))
                                .foregroundStyle(quality == selected ? Palette.accent : Palette.textPrimary)
                            Spacer()
                            // Özgün dosyalar ortalama 285 kbps; kesin boyut inince belli olur.
                            let kbps = quality.kbps > 0 ? quality.kbps : 285
                            Text("~" + S.size(Int64(seconds * Double(kbps) * 125))).font(.system(size: 15)).foregroundStyle(Palette.textSecondary)
                            Spacer().frame(width: 10)
                            Image(systemName: "checkmark").font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.accent)
                                .opacity(quality == selected ? 1 : 0)
                                .frame(width: 22)
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 14)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.top, 28)
            .padding(.bottom, 24)
        }
        .oxituneSheet()
    }
}
