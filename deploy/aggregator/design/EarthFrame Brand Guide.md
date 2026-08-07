
# EarthFrame Brand Guidelines
Brand Guidelines v1.0 — June 2026 — earthframe.com

Reference for applying the EarthFrame identity consistently across web, decks, reports, and products.

## Brand summary
EarthFrame is a Public Benefit Corporation building technology to reduce the energy and environmental footprint of large-scale AI systems while empowering communities. Tagline: **"Regenerative AI"**. The mark combines E and F letterforms unified by a leaf, representing the intersection of technology and the natural world.

---

## 1. Logo

- Primary logo file: leaf-in-EF mark (transparent PNG), plus wordmark "EarthFrame" set in Space Grotesk, 600 weight, uppercase, 0.14–0.22em letter-spacing.
- **Primary — Dark**: logo + wordmark on dark backgrounds (Forest `#111A11`). Default context for all brand materials.
- **Primary — Light**: logo + wordmark on light background (Stone `#F2F7F2`) for print, white-label reports, partner materials.
- **Monochrome**: single-color (grayscale, brightened/desaturated) for embossing, engraving, fax, or B/W print only.
- **Minimum clear space**: equal to the height of the leaf element (1× leaf height) on all sides. Nothing may enter this zone.
- **Don'ts**: do not recolor the gradient; do not flip/mirror; do not rotate; do not add glow/shadow/effects.

---

## 2. Color

### Brand gradient (signature element)
Three-stop gradient, left to right: `#2468CC` (EF Blue) → `#38B090` (EF Teal) → `#78CC44` (EF Green).
CSS: `linear-gradient(90deg, #2468CC, #38B090, #78CC44)`
This gradient bar is EarthFrame's most distinctive graphic device — use as a top/bottom edge rule on pages, slides, and key documents. Full-width: 6px height. Inline/decorative: 4px height, 60px wide.

### Primary brand colors
| Name | Hex | RGB | Role |
|---|---|---|---|
| EF Blue | `#2468CC` | 36, 104, 204 | Logo, CTAs, links, data accent |
| EF Teal | `#38B090` | 56, 176, 144 | Bullet markers, icons, dividers |
| EF Green | `#78CC44` | 120, 204, 68 | Logo tip, success states, emphasis |
| Mist | `#A8D4A8` | 168, 212, 168 | Headings on dark, large display text |
| Stone | `#F2F7F2` | 242, 247, 242 | Body text, off-white backgrounds |

### Backgrounds & structure
| Name | Hex | Role |
|---|---|---|
| Night | `#090E09` | Hero sections, title screens |
| Forest | `#111A11` | Primary content background |
| Canopy | `#1C2E1C` | Cards, panels, containers |
| Sage | `#6B9C6B` | Secondary text, captions, metadata |
| Amber | `#D4924A` | Warnings, highlights, data contrast |

### Additional accents (used in data viz / badges)
- Coral `#CC5544` — negative/error states
- Lavender `#7870CC` — data categorical accent
- Page background token (site-wide default body bg): `#0D150D`

### Data visualization palettes
- **Primary (6 categories)**: `#2468CC`, `#78CC44`, `#38B090`, `#D4924A`, `#CC5544`, `#7870CC`
- **Sequential green (continuous data)**, dark → light: `#1C2E1C`, `#2D4A2D`, `#3E6A3E`, `#5A8A5A`, `#78AA78`, `#A8D4A8`
- **Diverging (negative → positive)**: `#2468CC`, `#4A88E0`, `#A0C8F0`, `#F2F7F2` (midpoint), `#B0D4A0`, `#78AA78`, `#78CC44`

---

## 3. Typography

Two typefaces (plus one monospace for code/data):

| Role | Typeface | Weights | Source |
|---|---|---|---|
| Display (headlines, UI labels, eyebrows) | **Space Grotesk** | 400, 500, 600, 700 | Google Fonts |
| Body (paragraphs, long-form copy) | **DM Sans** | 300, 400, 500 (400 italic) | Google Fonts |
| Monospace (code, data labels only) | **JetBrains Mono** | 400, 500 | Google Fonts |

Google Fonts import:
```
family=Space+Grotesk:wght@400;500;600;700
family=DM+Sans:ital,wght@0,300;0,400;0,500;1,400
family=JetBrains+Mono:wght@400;500
```

### Type scale (reference: 1920×1080 slide canvas — scale proportionally for web viewport)
| Role | Font | Size | Weight | Color / notes |
|---|---|---|---|---|
| Display | Space Grotesk | 112px | 700 | Stone `#F2F7F2` |
| H1 — Page/Slide Title | Space Grotesk | 72px | 700 | Mist `#A8D4A8` |
| H2 — Section | Space Grotesk | 52px | 600 | Mist `#A8D4A8` |
| Eyebrow | Space Grotesk | 22px | 500 | Teal `#38B090`, all-caps, +0.18em tracking |
| Body Large | DM Sans | 28px | 300 | Stone `#F2F7F2` @ 85% opacity |
| Body | DM Sans | 24px | 300 | Stone `#F2F7F2` @ 82% opacity |
| Caption | DM Sans | 18px | 400 | Sage `#6B9C6B` |

Body line-height: 1.6. Headline letter-spacing: -0.02em to -0.025em (tighter at larger sizes).

---

## 4. Spacing & Grid

8px base grid — all margins, padding, and gaps should be multiples of 8.

| Token | Value | Use |
|---|---|---|
| `--space-1` | 8px | Icon gaps, tight inline |
| `--space-2` | 16px | Label to field |
| `--space-3` | 24px | List item gap |
| `--space-4` | 32px | Card padding |
| `--space-6` | 48px | Section elements |
| `--space-8` | 64px | Side margins |
| `--space-10` | 80px | Slide/page padding |
| `--space-15` | 120px | Major section gaps |

### Border radius
| Value | Use |
|---|---|
| 4px | Small UI — badges, tags, inline |
| 6px | Buttons, inputs |
| 10px | Cards, panels, dialogs |
| pill (100px) | Badges, toggles, chips |

### Slide/page margins (reference at 1920×1080)
- Top/bottom: 80px
- Left/right: 100px
- Left when an accent bar is present: 140px
- Footer clear space: 44px from bottom

---

## 5. Components

Build these as reusable web components/classes:

### Buttons
- **Primary**: gradient background `linear-gradient(135deg, #2468CC, #38B090)`, white text, Space Grotesk 600, 15px, 0.06em tracking, 14px/32px padding, 6px radius, no border.
- **Secondary**: transparent background, Mist text, 1.5px Teal border.
- **Positive/Go**: solid EF Green background, Night text.
- **Ghost**: Canopy background, Mist text.

### Badges (pill, 5px/14px padding, small colored dot optional)
- Green: bg `rgba(120,204,68,0.15)`, text EF Green, border `rgba(120,204,68,0.3)` — e.g. "Active"
- Blue: bg `rgba(36,104,204,0.15)`, text `#6BA8FF`, border `rgba(36,104,204,0.3)` — e.g. "In Progress"
- Teal: bg `rgba(56,176,144,0.15)`, text EF Teal, border `rgba(56,176,144,0.3)` — e.g. "Regenerative"
- Amber: bg `rgba(212,146,74,0.15)`, text Amber, border `rgba(212,146,74,0.3)` — e.g. "Review Needed"

### Cards
Background Forest, 10px radius, 32px padding, 1px Canopy border, optional 3px top accent border in Teal/Blue/Green to categorize content. Content stack: mono eyebrow label (12px, colored) → Space Grotesk title (22px/600, Mist) → DM Sans description (15px, Stone @75% opacity).

### Gradient bar (brand signature)
Full-width 6px gradient bar for slide/section edges; 4px, 60px-wide inline version for decorative rules. Always the 3-stop blue→teal→green gradient.

---

## 6. Photography & Imagery

Style: dark, moody, high-contrast, drawn from the natural world.

**Choose photos that:**
- Feature nature: ferns, moss, forests, water, soil
- Are dark-keyed with rich shadows and deep blacks
- Have dominant green, teal, or blue tones
- Convey scale and depth — macro or wide aerial shots

**Avoid photos that:**
- Are brightly lit, washed-out, or high-key
- Show stereotyped tech imagery (glowing servers, blue holograms)
- Look like clip-art or generic AI-generated stock
- Are warm orange or heavily red-toned

**Overlay rule**: when placing text over photography, always apply a dark overlay `rgba(9,14,9, 0.40–0.60)` to preserve contrast. Never place text over unmodified photography.

---

## 7. Voice & Tone

EarthFrame speaks with earned conviction — grounded, precise, genuinely hopeful. Not cheerleaders; stewards.

**Write like this:**
- Direct and declarative: "EarthFrame cuts inference energy by 94%."
- Mission-grounded: connect every claim back to the environmental or sovereignty benefit.
- Technically confident without jargon — you can say "inference" but explain what it costs.
- Respectful of the communities whose data you're protecting — never paternalistic.
- Quietly ambitious: let the scale of the mission speak for itself.

**Avoid:**
- Hyperbole: "revolutionary," "world-changing," "unprecedented" — show, don't proclaim.
- Corporate filler: "leveraging synergies," "best-in-class solutions."
- Greenwashing language: vague sustainability claims without data.
- Aggressive urgency ("Act now!") — EarthFrame is measured and long-term.
- Anthropomorphizing AI or overpromising what models can do.

### Naming conventions
| Use | Correct | Avoid |
|---|---|---|
| Company name | EarthFrame | Earthframe · earthframe · Earth Frame · EF |
| Wordmark display | EARTHFRAME (spaced caps) | EarthFrame in wordmark position |
| Tagline | Regenerative AI | Green AI · Eco AI · Sustainable AI |
| Company type | Public Benefit Corporation | Non-profit · NGO · startup |

---

## Appendix: CSS custom properties

```css
:root {
  --ef-blue: #2468CC;
  --ef-teal: #38B090;
  --ef-green: #78CC44;
  --ef-night: #090E09;
  --ef-forest: #111A11;
  --ef-canopy: #1C2E1C;
  --ef-sage: #6B9C6B;
  --ef-mist: #A8D4A8;
  --ef-stone: #F2F7F2;
  --ef-amber: #D4924A;
  --ef-coral: #CC5544;
  --ef-lavender: #7870CC;
  --ef-white: #F5FAF5;
  --font-display: 'Space Grotesk', sans-serif;
  --font-body: 'DM Sans', sans-serif;
  --font-mono: 'JetBrains Mono', monospace;
  --page-bg: #0D150D;
}
```

## Implementation notes for web application
- Default page background: Forest `#111A11` (or the darker `--page-bg: #0D150D` for hero/marketing pages). This is a dark-theme brand — do not build light-mode-first.
- Links: default color EF Blue `#2468CC` (or `#6BA8FF` on dark backgrounds for AA contrast), hover to Mist `#A8D4A8` or Teal `#38B090`.
- Apply the gradient bar as a top border on the main nav/header or as a section divider — it's the strongest brand recognition cue.
- Reuse the Do/Don't card pattern (green-tinted vs coral-tinted bordered panels) for any comparison or guidance content elsewhere on the site.
