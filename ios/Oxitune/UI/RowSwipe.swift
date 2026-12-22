import SwiftUI
import UIKit

extension View {
    /// Şarkı satırını sağa çekince sıraya ekler, sola çekince favoriye alır (ya da çıkarır).
    func trackSwipe(liked: Bool, onQueue: @escaping () -> Void, onFavorite: @escaping () -> Void) -> some View {
        modifier(TrackSwipe(liked: liked, onQueue: onQueue, onFavorite: onFavorite))
    }
}

private struct TrackSwipe: ViewModifier {
    let liked: Bool
    let onQueue: () -> Void
    let onFavorite: () -> Void
    @State private var offset: CGFloat = 0
    @State private var armed = false
    private static let limit: CGFloat = 72

    func body(content: Content) -> some View {
        content
            .disabled(offset != 0) // çekerken satır "çal" sayılmasın
            .background(Palette.bg)
            .offset(x: offset)
            .background {
                if offset != 0 {
                    HStack {
                        if offset < 0 { Spacer() }
                        VStack(spacing: 2) {
                            Image(systemName: offset > 0 ? "text.append" : (liked ? "heart.slash.fill" : "heart.fill")).font(.oxi(18, weight: .semibold))
                            Text(offset > 0 ? S.queueShort : S.favoriteShort).font(.oxi(11, weight: .medium))
                        }
                        .foregroundStyle(.white)
                        .frame(width: 72)
                        .scaleEffect(armed ? 1.12 : 0.9)
                        if offset > 0 { Spacer() }
                    }
                    .frame(maxHeight: .infinity)
                    .background(offset > 0 ? Color.orange : Palette.accent)
                }
            }
            .clipped()
            .animation(.spring(response: 0.25, dampingFraction: 0.7), value: armed)
            .modifier(HorizontalPan(changed: changed, ended: ended))
            .accessibilityAction(named: S.addToQueue, onQueue)
            .accessibilityAction(named: liked ? S.unfavorite : S.favorite, onFavorite)
    }

    private func changed(_ x: CGFloat) {
        // Eşiği geçince ağırlaşır.
        let far = abs(x) > Self.limit
        offset = far ? (x > 0 ? 1 : -1) * (Self.limit + (abs(x) - Self.limit) * 0.3) : x
        if far != armed {
            armed = far
            if far { Haptic.tap() }
        }
    }

    private func ended(_ completed: Bool) {
        let (fire, right) = (armed && completed, offset > 0)
        armed = false
        withAnimation(.spring(response: 0.35, dampingFraction: 0.85)) { offset = 0 }
        if fire { right ? onQueue() : onFavorite() }
    }
}

/// Yalnızca yatay başlayan çekmeyi yakalar; dikey kaydırma listede kalır.
private struct HorizontalPan: ViewModifier {
    let changed: (CGFloat) -> Void
    let ended: (Bool) -> Void

    func body(content: Content) -> some View {
        if #available(iOS 18.0, *) {
            content.gesture(PanRecognizer(changed: changed, ended: ended))
        } else {
            content.simultaneousGesture(
                DragGesture(minimumDistance: 24)
                    .onChanged { v in
                        if abs(v.translation.width) > abs(v.translation.height) * 1.5 { changed(v.translation.width) }
                    }
                    .onEnded { _ in ended(true) }
            )
        }
    }
}

@available(iOS 18.0, *)
private struct PanRecognizer: UIGestureRecognizerRepresentable {
    let changed: (CGFloat) -> Void
    let ended: (Bool) -> Void

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
            guard let pan = gesture as? UIPanGestureRecognizer else { return false }
            let v = pan.velocity(in: pan.view)
            return abs(v.x) > abs(v.y) * 1.5
        }
    }

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.maximumNumberOfTouches = 1
        pan.delegate = context.coordinator
        return pan
    }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        switch pan.state {
        case .began, .changed: changed(pan.translation(in: pan.view).x)
        case .ended: ended(true)
        case .cancelled, .failed: ended(false)
        default: break
        }
    }
}
