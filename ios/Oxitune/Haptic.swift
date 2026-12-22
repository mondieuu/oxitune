import UIKit

/// Dokunuşlarda hafif titreşim. Ayarlar'dan kapatılabilir.
@MainActor
enum Haptic {
    static var enabled = true
    private static let light = UIImpactFeedbackGenerator(style: .light)
    private static let notice = UINotificationFeedbackGenerator()

    static func tap() { if enabled { light.impactOccurred() } }
    static func success() { if enabled { notice.notificationOccurred(.success) } }
}
