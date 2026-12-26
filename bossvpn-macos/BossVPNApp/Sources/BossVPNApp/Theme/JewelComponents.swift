import SwiftUI

struct JewelPressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.97 : 1.0)
            .animation(.easeOut(duration: 0.14), value: configuration.isPressed)
    }
}

/// Family-specific etched geometry drawn in 15% white hairlines.
struct JewelEtchPattern: View {
    let family: JF.JewelFamily

    var body: some View {
        Canvas { ctx, size in
            guard family != .amber else { return }
            let strokeColor = JF.Palette.etch
            let lineWidth: CGFloat = 1.0

            switch family {
            case .teal:
                // Rotated nested polygon facets
                let cx = size.width * 0.5
                let cy = size.height * 0.5
                let maxR = max(size.width, size.height) * 0.62
                let layers: [(Double, CGFloat, Int)] = [
                    (0.18, maxR * 0.98, 6),
                    (0.55, maxR * 0.80, 5),
                    (0.92, maxR * 0.66, 6),
                    (1.30, maxR * 0.52, 5),
                    (1.72, maxR * 0.38, 4),
                ]
                for (angleOffset, r, sides) in layers {
                    var path = Path()
                    for i in 0..<sides {
                        let angle = angleOffset + (Double(i) / Double(sides)) * Double.pi * 2.0
                        let px = cx + CGFloat(cos(angle)) * r
                        let py = cy + CGFloat(sin(angle)) * r
                        if i == 0 {
                            path.move(to: CGPoint(x: px, y: py))
                        } else {
                            path.addLine(to: CGPoint(x: px, y: py))
                        }
                    }
                    path.closeSubpath()
                    ctx.stroke(path, with: .color(strokeColor), lineWidth: lineWidth)
                }

            case .violet:
                // Concentric rings rising from bottom-centre
                let cx = size.width * 0.5
                let cy = size.height * 0.94
                let step = max(14.0, min(size.width, size.height) * 0.14)
                for i in 1...8 {
                    let r = step * CGFloat(i)
                    let rect = CGRect(x: cx - r, y: cy - r, width: r * 2, height: r * 2)
                    ctx.stroke(Path(ellipseIn: rect), with: .color(strokeColor), lineWidth: lineWidth)
                }

            case .plum:
                // Broken horizontal ruled lines
                let pitch: CGFloat = max(12.0, min(18.0, size.height * 0.16))
                var row = 0
                var y: CGFloat = pitch * 0.6
                while y < size.height {
                    let offset = CGFloat((row % 3) * 18) - 10.0
                    var x: CGFloat = offset
                    while x < size.width + 20.0 {
                        let segLen = CGFloat(28 + ((row * 17 + Int(x)) % 34))
                        let gap = CGFloat(12 + ((row * 7) % 14))
                        var path = Path()
                        path.move(to: CGPoint(x: x, y: y))
                        path.addLine(to: CGPoint(x: x + segLen, y: y))
                        ctx.stroke(path, with: .color(strokeColor), lineWidth: lineWidth)
                        x += segLen + gap
                    }
                    y += pitch
                    row += 1
                }

            case .navy:
                // Dot grid (22pt pitch on full tiles, scaled gracefully on swatches)
                let pitch: CGFloat = max(10.0, min(22.0, min(size.width, size.height) * 0.22))
                let dotR: CGFloat = pitch >= 16 ? 1.25 : 0.9
                var y: CGFloat = pitch * 0.5
                while y < size.height {
                    var x: CGFloat = pitch * 0.5
                    while x < size.width {
                        let rect = CGRect(x: x - dotR, y: y - dotR, width: dotR * 2, height: dotR * 2)
                        ctx.fill(Path(ellipseIn: rect), with: .color(strokeColor))
                        x += pitch
                    }
                    y += pitch
                }

            case .amber:
                break
            }
        }
        .allowsHitTesting(false)
    }
}

/// Large continuous-corner jewel tile carrying the screen wall.
struct FacetTile: View {
    let family: JF.JewelFamily
    let title: String
    let subtitle: String
    var badgeText: String? = nil
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                RoundedRectangle(cornerRadius: JF.Radius.tile, style: .continuous)
                    .fill(family.gradient)

                JewelEtchPattern(family: family)
                    .clipShape(RoundedRectangle(cornerRadius: JF.Radius.tile, style: .continuous))

                VStack(spacing: 0) {
                    if let badgeText {
                        HStack {
                            Spacer()
                            Text(badgeText)
                                .font(JF.Typography.caption)
                                .foregroundStyle(JF.Palette.ink)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 4)
                                .background(JF.Palette.onJewelUnselectedChip, in: Capsule())
                        }
                        .padding(.top, 14)
                        .padding(.horizontal, 16)
                    }

                    Spacer()

                    Text(title)
                        .font(JF.Typography.tileTitle)
                        .foregroundStyle(JF.Palette.ink)
                        .multilineTextAlignment(.center)
                        .lineLimit(1)
                        .padding(.horizontal, 16)
                        .offset(y: badgeText == nil ? -6 : -4)

                    Spacer()

                    Text(subtitle)
                        .font(JF.Typography.tileCount)
                        .foregroundStyle(JF.Palette.onJewelCaption)
                        .lineLimit(1)
                        .padding(.horizontal, 16)
                        .padding(.bottom, 18)
                }
            }
            .frame(maxWidth: .infinity)
            .frame(height: 142)
            .contentShape(RoundedRectangle(cornerRadius: JF.Radius.tile, style: .continuous))
        }
        .buttonStyle(JewelPressStyle())
    }
}

/// Portrait squircle quick-access chip above the tile wall.
struct RecentChip: View {
    let family: JF.JewelFamily
    let systemImage: String
    let label: String
    var modeBadge: String? = nil
    var dimmed: Bool = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                RoundedRectangle(cornerRadius: JF.Radius.chip, style: .continuous)
                    .fill(family.gradient)

                JewelEtchPattern(family: family)
                    .clipShape(RoundedRectangle(cornerRadius: JF.Radius.chip, style: .continuous))

                VStack(spacing: 6) {
                    if let modeBadge {
                        HStack {
                            Spacer()
                            Text(modeBadge)
                                .font(.system(size: 9.5, weight: .bold))
                                .foregroundStyle(JF.Palette.ink)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(JF.Palette.onJewelUnselectedChip, in: Capsule())
                        }
                        .padding(.top, 8)
                        .padding(.horizontal, 8)
                    } else {
                        Spacer(minLength: 12)
                    }
                    Spacer(minLength: 0)
                    Image(systemName: systemImage)
                        .font(.system(size: 20, weight: .regular))
                        .foregroundStyle(family == .amber ? JF.Palette.amberGold : JF.Palette.ink)
                    Spacer(minLength: 0)
                    Text(label)
                        .font(JF.Typography.chipLabel)
                        .foregroundStyle(JF.Palette.ink)
                        .multilineTextAlignment(.center)
                        .lineLimit(2)
                        .padding(.horizontal, 8)
                        .padding(.bottom, 10)
                }
            }
            .frame(width: 100, height: 106)
            .opacity(dimmed ? 0.50 : 1.0)
            .contentShape(RoundedRectangle(cornerRadius: JF.Radius.chip, style: .continuous))
        }
        .buttonStyle(JewelPressStyle())
    }
}

/// 46pt mini jewel swatch leading list rows.
struct JewelSwatch: View {
    let family: JF.JewelFamily
    var systemImage: String? = nil
    var size: CGFloat = 46

    var body: some View {
        let radius = min(JF.Radius.swatch, size * 0.28)
        ZStack {
            RoundedRectangle(cornerRadius: radius, style: .continuous)
                .fill(family.gradient)
            JewelEtchPattern(family: family)
                .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            if let systemImage {
                Image(systemName: systemImage)
                    .font(.system(size: size * 0.40, weight: .medium))
                    .foregroundStyle(family == .amber ? JF.Palette.amberGold : JF.Palette.ink.opacity(0.92))
            }
        }
        .frame(width: size, height: size)
    }
}

/// Standard Jewel Facet list row with inset 1pt hairline divider.
struct JewelListRow<Trailing: View>: View {
    let family: JF.JewelFamily
    var systemImage: String? = nil
    let title: String
    let subtitle: String
    var showDivider: Bool = true
    @ViewBuilder var trailing: () -> Trailing

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 14) {
                JewelSwatch(family: family, systemImage: systemImage)
                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(JF.Typography.rowTitle)
                        .foregroundStyle(JF.Palette.ink)
                        .lineLimit(1)
                    Text(subtitle)
                        .font(JF.Typography.body)
                        .foregroundStyle(JF.Palette.secondary)
                        .lineLimit(1)
                        .textSelection(.enabled)
                }
                Spacer(minLength: 12)
                trailing()
            }
            .frame(minHeight: JF.Space.rowHeight)
            .padding(.vertical, 6)

            if showDivider {
                Rectangle()
                    .fill(JF.Palette.hairline)
                    .frame(height: 1)
                    .padding(.leading, 60)
            }
        }
    }
}

/// Capsule selector chip: selected = pure white with #111111 ink; unselected = Well #232326.
struct SelectorChip: View {
    let title: String
    var systemImage: String? = nil
    var isSelected: Bool = false
    var onJewel: Bool = false
    var disabled: Bool = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                if let systemImage {
                    Image(systemName: systemImage)
                        .font(.system(size: 12, weight: .semibold))
                }
                Text(title)
                    .font(JF.Typography.caption.weight(.semibold))
                    .lineLimit(1)
            }
            .padding(.horizontal, 15)
            .frame(height: 36)
            .foregroundStyle(isSelected ? JF.Palette.stage : (onJewel ? JF.Palette.ink : JF.Palette.unselectedChipText))
            .background(
                isSelected
                    ? JF.Palette.ink
                    : (onJewel ? JF.Palette.onJewelUnselectedChip : JF.Palette.well),
                in: Capsule()
            )
            .opacity(disabled ? 0.45 : 1.0)
        }
        .buttonStyle(JewelPressStyle())
        .disabled(disabled)
    }
}

/// Primary white capsule CTA (the only lit element on screen).
struct PrimaryPillButton: View {
    let title: String
    var systemImage: String? = nil
    var isLoading: Bool = false
    var disabled: Bool = false
    var height: CGFloat = 48
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if isLoading {
                    ProgressView()
                        .controlSize(.small)
                        .tint(JF.Palette.stage)
                } else if let systemImage {
                    Image(systemName: systemImage)
                        .font(.system(size: 14, weight: .semibold))
                }
                Text(title)
                    .font(JF.Typography.button)
                    .lineLimit(1)
            }
            .foregroundStyle(JF.Palette.stage)
            .frame(maxWidth: .infinity)
            .frame(height: height)
            .background(JF.Palette.ink.opacity(disabled ? 0.32 : 1.0), in: Capsule())
        }
        .buttonStyle(JewelPressStyle())
        .disabled(disabled || isLoading)
    }
}

/// Quiet dark well capsule action (destructive actions stay white with exclamationmark.circle).
struct WellPillButton: View {
    let title: String
    var systemImage: String? = nil
    var isDestructive: Bool = false
    var disabled: Bool = false
    var height: CGFloat = 48
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if let systemImage {
                    Image(systemName: systemImage)
                        .font(.system(size: 14, weight: .semibold))
                } else if isDestructive {
                    Image(systemName: "exclamationmark.circle")
                        .font(.system(size: 14, weight: .semibold))
                }
                Text(title)
                    .font(JF.Typography.button)
                    .lineLimit(1)
            }
            .foregroundStyle(JF.Palette.ink.opacity(disabled ? 0.45 : 1.0))
            .frame(maxWidth: .infinity)
            .frame(height: height)
            .background(JF.Palette.well, in: Capsule())
            .overlay(
                Capsule()
                    .stroke(JF.Palette.hairline, lineWidth: 1)
            )
        }
        .buttonStyle(JewelPressStyle())
        .disabled(disabled)
    }
}

/// Flat Raised container (#1B1B1D, 28pt continuous radius). Never nest inside another JewelPlate.
struct JewelPlate<Content: View>: View {
    var padding: CGFloat = 20
    @ViewBuilder let content: () -> Content

    var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: JF.Radius.stageCard, style: .continuous)
                    .fill(JF.Palette.raised)
            )
    }
}

/// Paired serif hero figures separated by a 1pt vertical hairline.
struct HeroStatPair: View {
    let leftValue: String
    let leftLabel: String
    let rightValue: String
    let rightLabel: String

    var body: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 4) {
                Text(leftValue)
                    .font(JF.Typography.heroFigure)
                    .foregroundStyle(JF.Palette.ink)
                    .monospacedDigit()
                Text(leftLabel)
                    .font(JF.Typography.meta)
                    .foregroundStyle(JF.Palette.tertiary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)

            Rectangle()
                .fill(JF.Palette.hairline)
                .frame(width: 1, height: 54)
                .padding(.horizontal, 24)

            VStack(alignment: .leading, spacing: 4) {
                Text(rightValue)
                    .font(JF.Typography.heroFigure)
                    .foregroundStyle(JF.Palette.ink)
                    .monospacedDigit()
                Text(rightLabel)
                    .font(JF.Typography.meta)
                    .foregroundStyle(JF.Palette.tertiary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// Flat well text field tailored for the dark Jewel Facet stage.
struct JewelTextField: View {
    let placeholder: String
    @Binding var text: String
    var monospaced: Bool = false

    var body: some View {
        TextField(
            "",
            text: $text,
            prompt: Text(placeholder).foregroundStyle(JF.Palette.tertiary)
        )
        .textFieldStyle(.plain)
        .font(monospaced ? JF.Typography.mono : JF.Typography.body)
        .foregroundStyle(JF.Palette.ink)
        .padding(.horizontal, 14)
        .frame(height: 40)
        .background(
            RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                .fill(JF.Palette.well)
        )
        .overlay(
            RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                .stroke(JF.Palette.hairline, lineWidth: 1)
        )
    }
}

struct JewelSecureField: View {
    let placeholder: String
    @Binding var text: String

    var body: some View {
        SecureField(
            "",
            text: $text,
            prompt: Text(placeholder).foregroundStyle(JF.Palette.tertiary)
        )
        .textFieldStyle(.plain)
        .font(JF.Typography.body)
        .foregroundStyle(JF.Palette.ink)
        .padding(.horizontal, 14)
        .frame(height: 40)
        .background(
            RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                .fill(JF.Palette.well)
        )
        .overlay(
            RoundedRectangle(cornerRadius: JF.Radius.field, style: .continuous)
                .stroke(JF.Palette.hairline, lineWidth: 1)
        )
    }
}

/// Dim well-stroked empty state card with serif title.
struct JewelEmptyState: View {
    let title: String
    var subtitle: String? = nil

    var body: some View {
        VStack(spacing: 6) {
            Text(title)
                .font(JF.Typography.sectionHead)
                .foregroundStyle(JF.Palette.ink.opacity(0.75))
            if let subtitle {
                Text(subtitle)
                    .font(JF.Typography.body)
                    .foregroundStyle(JF.Palette.tertiary)
                    .multilineTextAlignment(.center)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 36)
        .padding(.horizontal, 20)
        .overlay(
            RoundedRectangle(cornerRadius: JF.Radius.tile, style: .continuous)
                .stroke(JF.Palette.well, lineWidth: 1.5)
        )
    }
}

/// Floating Raised capsule bottom tab bar.
struct FloatingTabBar<Tab: Hashable & CaseIterable & Identifiable>: View where Tab.AllCases: RandomAccessCollection {
    @Binding var selection: Tab
    let label: (Tab) -> String
    let icon: (Tab, Bool) -> String
    let badgeCount: (Tab) -> Int

    var body: some View {
        HStack(spacing: 4) {
            ForEach(Tab.allCases) { tab in
                let active = selection == tab
                let badge = badgeCount(tab)
                Button {
                    withAnimation(.easeInOut(duration: 0.16)) {
                        selection = tab
                    }
                } label: {
                    VStack(spacing: 4) {
                        ZStack(alignment: .topTrailing) {
                            Image(systemName: icon(tab, active))
                                .font(.system(size: 18, weight: active ? .semibold : .regular))
                                .frame(height: 22)
                            if badge > 0 {
                                Text("\(badge)")
                                    .font(.system(size: 9.5, weight: .bold))
                                    .foregroundStyle(JF.Palette.stage)
                                    .padding(.horizontal, 4.5)
                                    .padding(.vertical, 1)
                                    .background(JF.Palette.ink, in: Capsule())
                                    .offset(x: 10, y: -5)
                            }
                        }
                        Text(label(tab))
                            .font(.system(size: 11, weight: active ? .semibold : .medium))
                            .lineLimit(1)
                    }
                    .foregroundStyle(active ? JF.Palette.ink : JF.Palette.tertiary)
                    .frame(maxWidth: .infinity)
                    .frame(height: 52)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 14)
        .frame(height: 62)
        .background(
            RoundedRectangle(cornerRadius: JF.Radius.stageCard, style: .continuous)
                .fill(JF.Palette.raised)
        )
        .overlay(
            RoundedRectangle(cornerRadius: JF.Radius.stageCard, style: .continuous)
                .stroke(JF.Palette.hairline, lineWidth: 1)
        )
        .padding(.horizontal, JF.Space.margin)
        .padding(.bottom, 14)
    }
}

/// Consistent section header in New York Bold serif.
struct JewelSectionHeader: View {
    let family: JF.JewelFamily?
    let title: String
    var countText: String? = nil

    var body: some View {
        HStack(spacing: 8) {
            if let family {
                Circle()
                    .fill(family.tone)
                    .frame(width: 8, height: 8)
            }
            Text(title)
                .font(JF.Typography.sectionHead)
                .foregroundStyle(JF.Palette.ink)
            Spacer()
            if let countText {
                Text(countText)
                    .font(JF.Typography.meta)
                    .foregroundStyle(JF.Palette.tertiary)
            }
        }
    }
}
