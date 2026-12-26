import SwiftUI

extension Color {
    init(hex: UInt32, opacity: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: opacity)
    }
}

/// Centralized Jewel Facet design tokens (derived strictly from DESIGN.md).
enum JF {
    enum Palette {
        static let stage = Color(hex: 0x111111)
        static let raised = Color(hex: 0x1B1B1D)
        static let well = Color(hex: 0x232326)
        static let hairline = Color(hex: 0x2A2A2D)

        static let ink = Color(hex: 0xFFFFFF)
        static let onJewelCaption = Color.white.opacity(0.78)
        static let onJewelUnselectedChip = Color.white.opacity(0.14)
        static let unselectedChipText = Color.white.opacity(0.80)
        static let secondary = Color(hex: 0xA3A3A8)
        static let tertiary = Color(hex: 0x6C6C72)

        static let etch = Color.white.opacity(0.15)
        static let amberGold = Color(hex: 0xF2C14E)
    }

    enum JewelFamily: String, CaseIterable, Sendable {
        case teal
        case violet
        case plum
        case navy
        case amber

        var tone: Color {
            switch self {
            case .teal: return Color(hex: 0x0F5A55)
            case .violet: return Color(hex: 0x8A63C9)
            case .plum: return Color(hex: 0x8E3A5E)
            case .navy: return Color(hex: 0x14326B)
            case .amber: return Color(hex: 0x6B5216)
            }
        }

        var deep: Color {
            switch self {
            case .teal: return Color(hex: 0x0B3F3C)
            case .violet: return Color(hex: 0x6A4BA3)
            case .plum: return Color(hex: 0x6E2B48)
            case .navy: return Color(hex: 0x0E2350)
            case .amber: return Color(hex: 0x54400F)
            }
        }

        var gradient: LinearGradient {
            LinearGradient(
                colors: [tone, deep],
                startPoint: .top,
                endPoint: .bottom
            )
        }
    }

    enum Radius {
        static let swatch: CGFloat = 14
        static let field: CGFloat = 14
        static let chip: CGFloat = 22
        static let stageCard: CGFloat = 28
        static let tile: CGFloat = 32
        static let pill: CGFloat = 9999
    }

    enum Space {
        static let margin: CGFloat = 20
        static let tileGap: CGFloat = 12
        static let chipGap: CGFloat = 8
        static let sectionGap: CGFloat = 24
        static let rowHeight: CGFloat = 72
    }

    enum Typography {
        static let display = Font.system(size: 34, weight: .bold, design: .serif)
        static let pageTitle = Font.system(size: 30, weight: .bold, design: .serif)
        static let heroFigure = Font.system(size: 44, weight: .bold, design: .serif)
        static let tileTitle = Font.system(size: 24, weight: .bold, design: .serif)
        static let sectionHead = Font.system(size: 20, weight: .bold, design: .serif)
        static let rowTitle = Font.system(size: 16, weight: .semibold, design: .serif)
        static let tileCount = Font.system(size: 14, weight: .regular)
        static let body = Font.system(size: 14, weight: .regular)
        static let chipLabel = Font.system(size: 13, weight: .bold, design: .rounded)
        static let meta = Font.system(size: 13, weight: .regular)
        static let caption = Font.system(size: 12, weight: .medium)
        static let mono = Font.system(size: 12.5, weight: .regular, design: .monospaced)
        static let button = Font.system(size: 15, weight: .semibold)
    }
}
