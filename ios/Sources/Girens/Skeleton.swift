import SwiftUI

/// Paints the place of something that is still being asked for: a quiet
/// surface a light moves over, in the shape of what comes.
struct Bone: View {
    var corner: CGFloat = 6
    @State private var at: CGFloat = 0
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        GeometryReader { space in
            // The light is as wide as the bone and crosses it from left to right.
            let start = (at * 3 - 1.5) * space.size.width
            LinearGradient(
                colors: [Color(.systemFill), Color(.quaternarySystemFill), Color(.systemFill)],
                startPoint: UnitPoint(x: start / max(space.size.width, 1), y: 0),
                endPoint: UnitPoint(x: start / max(space.size.width, 1) + 1, y: 0.5)
            )
        }
        .clipShape(RoundedRectangle(cornerRadius: corner))
        .onAppear {
            // Who asked for less motion gets the surface alone.
            if still { return }
            withAnimation(.linear(duration: 1.3).repeatForever(autoreverses: false)) {
                at = 1
            }
        }
        .accessibilityHidden(true)
    }
}

/// The place of an `ItemCard`: as high as one, so that nothing moves when
/// it comes. As wide as the frame it is given.
struct SkeletonCard: View {
    var ratio: CGFloat = 2.0 / 3.0

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Bone(corner: coverCorner).aspectRatio(ratio, contentMode: .fit)
            Bone().frame(width: 72, height: 12).padding(.top, 10)
            Bone().frame(width: 44, height: 10).padding(.top, 8).padding(.bottom, 6)
        }
        .padding(.horizontal, 2)
    }
}

/// The place of an `ItemRow` that is being asked for.
struct SkeletonRow: View {
    var title: String?
    var cardWidth: CGFloat = 116
    var ratio: CGFloat = 2.0 / 3.0

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let title {
                Heading(title)
            } else {
                Bone().frame(width: 140, height: 16).padding(.leading, 16).padding(.top, 24).padding(.bottom, 14)
            }
            // More cards than fit: the row runs off the screen like a real one.
            HStack(alignment: .top, spacing: 12) {
                ForEach(0..<5, id: \.self) { _ in
                    SkeletonCard(ratio: ratio).frame(width: cardWidth)
                }
            }
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .clipped()
        }
    }
}

/// The place of an `ItemLine`.
struct SkeletonLine: View {
    var ratio: CGFloat = 1

    var body: some View {
        HStack(spacing: 12) {
            Bone(corner: coverCorner).aspectRatio(ratio, contentMode: .fit).frame(height: 56)
            VStack(alignment: .leading, spacing: 8) {
                Bone().frame(width: 180, height: 14)
                Bone().frame(width: 96, height: 10)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
    }
}

/// A few lines, for a list that is being asked for.
struct SkeletonLines: View {
    var count = 5
    var ratio: CGFloat = 1

    var body: some View {
        VStack(spacing: 0) {
            ForEach(0..<count, id: \.self) { _ in
                SkeletonLine(ratio: ratio)
            }
        }
    }
}

/// How long the names of lines are that are not there yet: not all as long.
private let nameWidths: [CGFloat] = [180, 130, 210, 150]

/// The place of an `ItemLine` with a number: a track of an album. With
/// `about` it has a line under its name, as an episode of a podcast has.
struct SkeletonNumberedLine: View {
    let index: Int
    var about = false

    var body: some View {
        HStack(spacing: 0) {
            Bone().frame(width: 12, height: 12).frame(width: 32, alignment: .leading)
            VStack(alignment: .leading, spacing: 8) {
                Bone().frame(width: nameWidths[index % nameWidths.count], height: 14)
                if about {
                    Bone().frame(width: 96, height: 10)
                }
            }
            Spacer(minLength: 0)
            // Its length, before the button of its menu.
            Bone().frame(width: 30, height: 10).padding(.leading, 12).padding(.trailing, 40)
        }
        // As high as that button.
        .frame(height: 44)
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
    }
}

/// Lines of text without a picture, as the settings have.
struct SkeletonTexts: View {
    var count = 4

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(0..<count, id: \.self) { index in
                VStack(alignment: .leading, spacing: 8) {
                    Bone().frame(width: nameWidths[index % nameWidths.count], height: 14)
                    Bone().frame(width: 96, height: 10)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
