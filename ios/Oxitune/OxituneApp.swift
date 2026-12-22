import SwiftUI
import UIKit

@main
struct OxituneApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var vm = AppModel()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            OxituneRoot()
                .environment(vm)
                .dismissesKeyboardOnTap()
                .onOpenURL { vm.openLink($0) }
                .preferredColorScheme(vm.theme == .system ? nil : (vm.theme == .light ? .light : .dark))
                .tint(Palette.accent)
        }
        .onChange(of: phase) { _, now in
            vm.foreground = now != .background
        }
    }
}

final class AppDelegate: NSObject, UIApplicationDelegate {
    /// Uygulama kapalıyken ya da askıdayken biten indirmeler için sistem buradan haber verir.
    func application(_ application: UIApplication, handleEventsForBackgroundURLSession identifier: String, completionHandler: @escaping () -> Void) {
        Downloader.shared.backgroundCompletion = completionHandler
    }
}
