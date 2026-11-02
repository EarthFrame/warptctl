# EarthFrame Brand Guidelines
Brand Guidelines v1.1 — August 2026 — earthframe.com

Reference for applying the EarthFrame identity consistently across web, decks, reports, and products.

---

## 1. Logo

- **Primary Logo**: The official EarthFrame gradient mark: `https://public.earthframe.com/images/earthframe-logo-tightcropped.png`.
- **Nav Anchor**: Set at a precise `18px` height in the sticky navigation bar. This is the primary point of brand recognition.
- **Hero Absence**: The logo is intentionally removed from the main hero section to allow the **"Bring the Data Home."** typographic identity to command the entry experience.
- **Wordmark**: "EarthFrame" set in Space Grotesk, 600 weight, uppercase, 0.22em letter-spacing.
- **Color Integrity**: Always use the full-color gradient mark. Do not use monochromatic or "white-out" versions unless strictly required for accessibility.

---

## 2. Color

### Brand Gradient (The "Creative Heartbeat")
Three-stop gradient: `#2468CC` (EF Blue) → `#38B090` (EF Teal) → `#78CC44` (EF Green).
- **Use Case**: 1px navigation divider, hero title highlights, and primary CTAs.
- **Constraint**: Reserve the gradient for "impact moments." Use monochromatic structural elements elsewhere.

### The "Enterprise Technical" Palette
| Name | Hex | Role |
|---|---|---|
| EF White | `#F5FAF5` | Primary display headings |
| Mist | `#A8D4A8` | Secondary headers, large body |
| Stone | `#F2F7F2` | Standard body text |
| Sage | `#6B9C6B` | Metadata, mono labels, captions |
| Canopy | `#1C2E1C` | Borders, structural lines |
| Night | `#090E09` | Hero backgrounds, title screens |
| Forest | `#111A11` | Primary content background |

---

## 3. Typography (Enterprise Technical Style)

EarthFrame uses a highly restrained, high-density typographic style for all technical and platform content.

### Type scale (Web Viewport)
| Role | Font | Weight | Tracking | Color |
|---|---|---|---|---|
| Hero Display | Space Grotesk | 800 | -0.05em | Vertical Metallic Gradient |
| Inner H1 | Space Grotesk | 800 | -0.05em | Vertical Metallic Gradient |
| Section H2 | Space Grotesk | 700 | 0.12em | White (All-caps) |
| Technical H3 | Space Grotesk | 600 | 0.05em | Mist (All-caps) |
| Body Standard | DM Sans | 400 | Normal | Stone (85% Opacity) |
| Monospace | JetBrains Mono | 400 | Normal | Sage |

### Core Principles
- **Typographic Declarativism**: Heavy 800 weights for primary headers create an architectural, authoritative block.
- **Metallic Gradients**: Vertical gradient from White `#F5FAF5` (top) to Mist `#A8D4A8` (bottom) for all H1s.
- **Technical Density**: Left-aligned, generous line-height (`1.8`) for narrative content (Mission, Core Values) to evoke a premium technical monograph.

---

## 4. Components

### Technical Panels (Modular Density)
- **Style**: Transparent background, sharp 1px border (`#1C2E1C`), minimal 4px radius.
- **Interactions**: No movement on hover. Clean inversion (White background, Night text) for primary buttons and links.

### Signature Highlight
Isolate one key word in a hero heading and apply the **Brand Gradient** with a subtle brand-colored glow (`rgba(56, 176, 144, 0.5)`). Use once per page maximum.

---

## 5. Mobile Performance & Rendering

To maintain the premium "Enterprise Technical" feel on mobile devices without sacrificing performance:

- **Backdrop Blurs**: Capped at `8px` on mobile viewports. Default to `0.98` opacity for background containers to preserve legibility.
- **Background Stability**: Do not use `position: fixed` or `background-attachment: fixed` on mobile. Use `position: absolute` with standard scroll behavior to prevent viewport "jumping" during UI resizing.
- **GPU Offloading**: Apply `transform: translateZ(0)` and `backface-visibility: hidden` to any layer using gradients, transparency, or animations.
- **Texture Density**: Reduce the opacity of complex CSS patterns (like the mesh texture) by at least 60% on small screens.

---

## 6. Photography & Imagery

Style: dark, moody, high-contrast, drawn from the natural world.
- **Choose**: Ferns, moss, rich shadows, deep blacks, macro nature.
- **Avoid**: Bright lights, generic tech stock, warm oranges/reds.
- **Overlay**: Always apply `rgba(9,14,9, 0.40–0.60)` when placing text over photography.
