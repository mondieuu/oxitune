import SwiftUI

/// Ayarlar. Yeni bir ayar eklemek için: bir SettingsGroup içine SettingsRow, SettingsToggle ya da SettingsPicker koymak yeterli.
struct SettingsScreen: View {
    @Environment(AppModel.self) private var vm
    let bottomPad: CGFloat
    @State private var confirmRemove = false
    @State private var confirmSignOut = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                BackButton(title: S.myMusic) { vm.settingsOpen = false }.offset(x: -4).padding(.top, 6)
                Text(S.settings).largeTitle().padding(.top, 6)

                account.padding(.top, 18)

                SettingsGroup(title: S.appearance) {
                    SettingsPicker(icon: "circle.lefthalf.filled", color: .indigo, title: S.themeTitle, options: Theme.allCases, selected: vm.theme, name: S.themeName) { vm.chooseTheme($0) }
                    SettingsPicker(icon: "globe", color: .blue, title: S.languageTitle, options: Language.allCases, selected: S.language, name: S.languageName, divider: true) { vm.chooseLanguage($0) }
                    SettingsToggle(icon: "hand.tap.fill", color: .teal, title: S.haptics, isOn: vm.haptics, divider: true) { vm.chooseHaptics($0) }
                }
                SettingsGroup(title: S.playback) {
                    SettingsPicker(icon: "antenna.radiowaves.left.and.right", color: .green, title: S.cellularShort, options: Quality.allCases.reversed(), selected: vm.streamQuality, name: S.quality) { vm.chooseStreamQuality($0) }
                    SettingsToggle(icon: "waveform", color: .orange, title: S.normalize, isOn: vm.normalize, divider: true) { vm.chooseNormalize($0) }
                }
                SettingsGroup(title: S.downloads) {
                    SettingsPicker(icon: "arrow.down.circle.fill", color: Palette.accent, title: S.downloadShort, options: Quality.allCases, selected: vm.quality, name: S.quality) { vm.chooseQuality($0) }
                    SettingsToggle(icon: "wifi", color: .blue, title: S.wifiOnly, isOn: vm.wifiOnly, divider: true) { vm.chooseWifiOnly($0) }
                    SettingsRow(icon: "internaldrive.fill", iconColor: .gray, title: S.usedSpace, value: S.size(vm.offline.bytes), divider: true)
                    if !vm.offline.lists.isEmpty {
                        SettingsRow(icon: "trash.fill", iconColor: .red, title: S.removeAllDownloads, divider: true, color: Palette.accent) { confirmRemove = true }
                    }
                }
                SettingsGroup(title: S.library) {
                    SettingsRow(icon: "square.and.arrow.up.fill", iconColor: .purple, title: S.uploadSong, divider: false,
                                color: vm.offline.isOffline ? Palette.textSecondary : Palette.textPrimary, chevron: true) { vm.openUpload() }
                    if !vm.recentSearches.isEmpty {
                        SettingsRow(icon: "magnifyingglass", iconColor: .gray, title: S.clearSearches, divider: true) { vm.clearRecentSearches() }
                    }
                }
                SettingsGroup(title: S.about) {
                    SettingsRow(icon: "info.circle.fill", iconColor: .gray, title: S.version, value: Build.version)
                    SettingsRow(icon: "arrow.triangle.2.circlepath", iconColor: .green, title: vm.checkingUpdate ? S.checking : S.checkUpdates, divider: true) { vm.checkForUpdate() }
                }
                Button { confirmSignOut = true } label: {
                    Text(S.signOut).font(.oxi(17)).foregroundStyle(Palette.accent)
                        .frame(maxWidth: .infinity)
                        .frame(minHeight: 50)
                        .background(Palette.elevated, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                }
                .buttonStyle(Bounce(scale: 0.98))
                .padding(.top, 30)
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
        .background(Color.clear.alert(S.removeAllDownloads, isPresented: $confirmRemove) {
            Button(S.cancel, role: .cancel) {}
            Button(S.remove, role: .destructive) { vm.removeAllDownloads() }
        } message: {
            Text(S.removeDownloadText)
        })
        .background(Color.clear.alert(S.signOutQuestion, isPresented: $confirmSignOut) {
            Button(S.cancel, role: .cancel) {}
            Button(S.signOut, role: .destructive) { vm.logout() }
        } message: {
            Text(S.signOutText)
        })
    }

    /// Kim, hangi sunucuda: en üstte tek kart.
    private var account: some View {
        HStack(spacing: 14) {
            Text(String(vm.username.prefix(1)).uppercased())
                .font(.oxi(22, weight: .bold)).foregroundStyle(.white)
                .frame(width: 52, height: 52)
                .background(Palette.accent.gradient, in: Circle())
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(vm.username).font(.oxi(19, weight: .semibold)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                HStack(spacing: 5) {
                    Circle().fill(vm.offline.isOffline ? Color.gray : .green).frame(width: 7, height: 7)
                    Text(vm.offline.isOffline ? S.offlineBanner : vm.serverInUse).font(.oxi(13)).foregroundStyle(Palette.textSecondary)
                        .lineLimit(1).truncationMode(.middle)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(14)
        .background(Palette.elevated, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}

private struct SettingsGroup<Content: View>: View {
    let title: String
    @ViewBuilder let content: () -> Content

    var body: some View {
        Text(title).font(.oxi(13)).foregroundStyle(Palette.textSecondary)
            .accessibilityAddTraits(.isHeader)
            .padding(.leading, 16)
            .padding(.top, 26)
            .padding(.bottom, 8)
        VStack(spacing: 0, content: content)
            .background(Palette.elevated, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

private struct SettingsIcon: View {
    let name: String
    let color: Color

    var body: some View {
        Image(systemName: name).font(.system(size: 14, weight: .semibold)).foregroundStyle(.white)
            .frame(width: 29, height: 29)
            .background(color, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
            .accessibilityHidden(true)
    }
}

private struct SettingsRow: View {
    let icon: String
    let iconColor: Color
    let title: String
    var value: String?
    var divider = false
    var color = Palette.textPrimary
    var chevron = false
    var onClick: (() -> Void)?

    private var row: some View {
        HStack(spacing: 14) {
            SettingsIcon(name: icon, color: iconColor)
            Text(title).font(.oxi(17)).foregroundStyle(color).lineLimit(1).minimumScaleFactor(0.8).layoutPriority(1)
            Text(value ?? "").font(.oxi(15)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .trailing)
            if chevron { Image(systemName: "chevron.right").font(.oxi(13, weight: .semibold)).foregroundStyle(Palette.textTertiary) }
        }
        .settingsRow()
    }

    var body: some View {
        VStack(spacing: 0) {
            if divider { Hairline().padding(.leading, 59) }
            if let onClick {
                Button(action: onClick) { row }.buttonStyle(.plain)
            } else {
                row.accessibilityElement(children: .combine)
            }
        }
    }
}

private struct SettingsToggle: View {
    let icon: String
    let color: Color
    let title: String
    let isOn: Bool
    var divider = false
    let onChange: (Bool) -> Void

    var body: some View {
        VStack(spacing: 0) {
            if divider { Hairline().padding(.leading, 59) }
            Toggle(isOn: Binding(get: { isOn }, set: onChange)) {
                HStack(spacing: 14) {
                    SettingsIcon(name: icon, color: color)
                    Text(title).font(.oxi(17)).foregroundStyle(Palette.textPrimary).lineLimit(2)
                }
            }
            .tint(.green)
            .settingsRow()
        }
    }
}

/// Seçenekleri açılır menüde duran ayar; seçili olan sağda yazar.
private struct SettingsPicker<Option: Hashable>: View {
    let icon: String
    let color: Color
    let title: String
    let options: [Option]
    let selected: Option
    let name: (Option) -> String
    var divider = false
    let onSelect: (Option) -> Void

    var body: some View {
        VStack(spacing: 0) {
            if divider { Hairline().padding(.leading, 59) }
            Menu {
                Picker(title, selection: Binding(get: { selected }, set: onSelect)) {
                    ForEach(options, id: \.self) { Text(name($0)).tag($0) }
                }
            } label: {
                HStack(spacing: 14) {
                    SettingsIcon(name: icon, color: color)
                    Text(title).font(.oxi(17)).foregroundStyle(Palette.textPrimary).lineLimit(1).minimumScaleFactor(0.8).layoutPriority(1)
                    Text(name(selected)).font(.oxi(15)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                    Image(systemName: "chevron.up.chevron.down").font(.oxi(12, weight: .semibold)).foregroundStyle(Palette.textTertiary)
                }
                .settingsRow()
            }
        }
    }
}

private extension View {
    func settingsRow() -> some View {
        padding(.horizontal, 16).padding(.vertical, 10).frame(minHeight: 50).contentShape(Rectangle())
    }
}
