import SwiftUI

/// The button for what a page is mainly for, in the main colour and as
/// wide as the room it gets.
struct MainButton<Content: View>: View {
    let onClick: () -> Void
    var enabled = true
    @ViewBuilder let content: Content

    init(onClick: @escaping () -> Void, enabled: Bool = true, @ViewBuilder content: () -> Content) {
        self.onClick = onClick
        self.enabled = enabled
        self.content = content()
    }

    var body: some View {
        Button(action: onClick) {
            HStack(spacing: 6) { content }
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(.borderedProminent)
        .controlSize(.large)
        .disabled(!enabled)
    }
}
