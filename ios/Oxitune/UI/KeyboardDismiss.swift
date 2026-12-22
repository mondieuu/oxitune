import SwiftUI
import UIKit

extension View {
    /// Yazı alanının dışına dokununca klavyeyi kapatır. Pencereye bir kez eklenir, bütün ekranlarda geçerlidir;
    /// dokunuşu tüketmez, yani altındaki düğme ya da şarkı yine çalışır.
    func dismissesKeyboardOnTap() -> some View { background(KeyboardDismisser().accessibilityHidden(true)) }
}

private struct KeyboardDismisser: UIViewRepresentable {
    func makeUIView(context: Context) -> Probe { Probe() }
    func updateUIView(_ view: Probe, context: Context) {}

    final class Probe: UIView, UIGestureRecognizerDelegate {
        private lazy var tap: UITapGestureRecognizer = {
            let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
            tap.cancelsTouchesInView = false
            tap.delegate = self
            return tap
        }()

        override func didMoveToWindow() {
            super.didMoveToWindow()
            tap.view?.removeGestureRecognizer(tap)
            window?.addGestureRecognizer(tap)
        }

        @objc private func tapped() {
            guard let window, let field = Self.editing(in: window) else { return }
            // Alanın çevresindeki büyüteç ve temizleme düğmesi de alandan sayılır.
            let area = field.convert(field.bounds, to: window).insetBy(dx: -48, dy: -14)
            if !area.contains(tap.location(in: window)) { field.resignFirstResponder() }
        }

        private static func editing(in view: UIView) -> UIView? {
            if view.isFirstResponder { return view is UITextInput ? view : nil }
            for child in view.subviews {
                if let found = editing(in: child) { return found }
            }
            return nil
        }

        /// Ad sorulan kutularda (UIAlertController) klavye kapanırsa kutu yer değiştirir ve "Oluştur"a basış boşa gider.
        func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            var top = window?.rootViewController
            while let next = top?.presentedViewController { top = next }
            return !(top is UIAlertController)
        }

        func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
    }
}
