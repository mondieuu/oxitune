import SwiftUI

/// Ayarlar. Yeni bir ayar eklemek için: bir SettingsGroup içine SettingsRow koymak yeterli.
struct SettingsScreen: View {
    @Environment(AppModel.self) private var vm
    let bottomPad: CGFloat
    @State private var confirmRemove = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                BackButton(title: S.myMusic) { vm.settingsOpen = false }.offset(x: -4).padding(.top, 6)
                Text(S.settings).largeTitle().padding(.top, 6)

                SettingsGroup(title: S.languageTitle) {
                    ForEach(Array(Language.allCases.enumerated()), id: \.offset) { i, language in
                        SettingsRow(title: S.languageName(language), divider: i > 0, checked: S.language == language) { vm.chooseLanguage(language) }
                    }
                }
                SettingsGroup(title: S.appearance) {
                    ForEach(Array(Theme.allCases.enumerated()), id: \.offset) { i, theme in
                        SettingsRow(title: S.themeName(theme), divider: i > 0, checked: vm.theme == theme) { vm.chooseTheme(theme) }
                    }
                }
                SettingsGroup(title: S.playback) {
                    SettingsRow(title: S.normalize, checked: vm.normalize) { vm.chooseNormalize(!vm.normalize) }
                }
                SettingsGroup(title: S.streamQuality) {
                    ForEach(Array(Quality.allCases.reversed().enumerated()), id: \.offset) { i, quality in
                        SettingsRow(title: S.quality(quality), divider: i > 0, checked: vm.streamQuality == quality) { vm.chooseStreamQuality(quality) }
                    }
                }
                SettingsGroup(title: S.library) {
                    SettingsRow(title: S.uploadSong, color: vm.offline.isOffline ? Palette.textSecondary : Palette.accent) { vm.openUpload() }
                    SettingsRow(title: S.fetchSongs, divider: true, color: vm.offline.isOffline ? Palette.textSecondary : Palette.accent) { vm.openFetch() }
                }
                SettingsGroup(title: S.downloadQuality) {
                    ForEach(Array(Quality.allCases.enumerated()), id: \.offset) { i, quality in
                        SettingsRow(title: S.quality(quality), divider: i > 0, checked: vm.quality == quality) { vm.chooseQuality(quality) }
                    }
                }
                SettingsGroup(title: S.downloads) {
                    SettingsRow(title: S.wifiOnly, checked: vm.wifiOnly) { vm.chooseWifiOnly(!vm.wifiOnly) }
                    SettingsRow(title: S.usedSpace, value: S.size(vm.offline.bytes), divider: true)
                    if !vm.offline.lists.isEmpty {
                        SettingsRow(title: S.removeAllDownloads, divider: true, color: Palette.accent) { confirmRemove = true }
                    }
                }
                SettingsGroup(title: S.account) {
                    SettingsRow(title: S.user, value: vm.username)
                    SettingsRow(title: S.server, value: vm.serverInUse, divider: true)
                    SettingsRow(title: S.signOut, divider: true, color: Palette.accent) { vm.logout() }
                }
                SettingsGroup(title: S.about) {
                    SettingsRow(title: S.version, value: Build.version)
                    SettingsRow(title: vm.checkingUpdate ? S.checking : S.checkUpdates, divider: true, color: Palette.accent) { vm.checkForUpdate() }
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, bottomPad)
        }
        .background(Palette.bg.ignoresSafeArea())
        .alert(item: Bindable(vm).updateNotice) { notice in
            if let url = notice.url {
                return Alert(
                    title: Text(notice.title), message: Text(notice.text),
                    primaryButton: .default(Text(S.openGitHub)) { UIApplication.shared.open(url) },
                    secondaryButton: .cancel(Text(S.ok))
                )
            }
            return Alert(title: Text(notice.title), message: Text(notice.text), dismissButton: .default(Text(S.ok)))
        }
        .alert(S.removeAllDownloads, isPresented: $confirmRemove) {
            Button(S.cancel, role: .cancel) {}
            Button(S.remove, role: .destructive) { vm.removeAllDownloads() }
        } message: {
            Text(S.removeDownloadText)
        }
    }
}

private struct SettingsGroup<Content: View>: View {
    let title: String
    @ViewBuilder let content: () -> Content

    var body: some View {
        Text(title).font(.oxi(13)).foregroundStyle(Palette.textSecondary)
            .padding(.leading, 16)
            .padding(.top, 26)
            .padding(.bottom, 8)
        VStack(spacing: 0, content: content)
            .background(Palette.elevated, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

private struct SettingsRow: View {
    let title: String
    var value: String?
    var divider = false
    var checked = false
    var color = Palette.textPrimary
    var onClick: (() -> Void)?

    private var row: some View {
        HStack(spacing: 16) {
            Text(title).font(.oxi(17)).foregroundStyle(color).lineLimit(1).layoutPriority(1)
            Text(value ?? "").font(.oxi(15)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: .infinity, alignment: .trailing)
            if checked {
                Image(systemName: "checkmark").font(.oxi(17, weight: .semibold)).foregroundStyle(Palette.accent)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .frame(minHeight: 50)
        .contentShape(Rectangle())
    }

    var body: some View {
        VStack(spacing: 0) {
            if divider { Hairline().padding(.leading, 16) }
            if let onClick {
                Button(action: onClick) { row }.buttonStyle(.plain)
            } else {
                row
            }
        }
    }
}
