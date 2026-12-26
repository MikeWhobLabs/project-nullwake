//! Authentic 1947 vector-stroke typeface families for optical hypothesis testing (M11A).
//!
//! Renders sharp, antialiased ink-density maps `[0.0, 1.0]` (`0.0` = paper, `1.0` = ink)
//! ready for convolution with any empirical or physical 2D PSF kernel.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::font::{render_phrase_gray, render_single_char_template, ForwardOpticsParams};

/// Candidate 1947 teleprinter / typewriter typeface families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypefaceFamily {
    /// 1940s Teletype Corp. Model 15/19 monoline Gothic sans-serif.
    TeletypeModel15Gothic,
    /// Narrower bold Western Union teleprinter Gothic sans-serif.
    WesternUnionCondensed,
    /// 1940s Royal/Underwood/Remington Pica slab-serif.
    Typewriter1947PicaSerif,
    /// Heavy cotton-ribbon typewriter/teleprinter ink spread.
    Typewriter1947BoldRibbon,
    /// M10C baseline `11x15` bitmap font (sharp unblurred reference).
    LegacyBitmap11x15,
}

impl TypefaceFamily {
    pub const ALL: [TypefaceFamily; 5] = [
        TypefaceFamily::TeletypeModel15Gothic,
        TypefaceFamily::WesternUnionCondensed,
        TypefaceFamily::Typewriter1947PicaSerif,
        TypefaceFamily::Typewriter1947BoldRibbon,
        TypefaceFamily::LegacyBitmap11x15,
    ];

    pub fn all() -> &'static [TypefaceFamily] {
        &Self::ALL
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TeletypeModel15Gothic => "TeletypeModel15Gothic",
            Self::WesternUnionCondensed => "WesternUnionCondensed",
            Self::Typewriter1947PicaSerif => "Typewriter1947PicaSerif",
            Self::Typewriter1947BoldRibbon => "Typewriter1947BoldRibbon",
            Self::LegacyBitmap11x15 => "LegacyBitmap11x15",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "TeletypeModel15Gothic" => Some(Self::TeletypeModel15Gothic),
            "WesternUnionCondensed" => Some(Self::WesternUnionCondensed),
            "Typewriter1947PicaSerif" => Some(Self::Typewriter1947PicaSerif),
            "Typewriter1947BoldRibbon" => Some(Self::Typewriter1947BoldRibbon),
            "LegacyBitmap11x15" => Some(Self::LegacyBitmap11x15),
            _ => None,
        }
    }

    pub fn style(self) -> TypefaceStyle {
        match self {
            Self::TeletypeModel15Gothic => TypefaceStyle {
                stroke_width: 0.145,
                serif_len: 0.0,
                width_scale: 0.72,
                bowl_power: 3.2,
            },
            Self::WesternUnionCondensed => TypefaceStyle {
                stroke_width: 0.175,
                serif_len: 0.0,
                width_scale: 0.62,
                bowl_power: 3.0,
            },
            Self::Typewriter1947PicaSerif => TypefaceStyle {
                stroke_width: 0.115,
                serif_len: 0.15,
                width_scale: 0.74,
                bowl_power: 2.0,
            },
            Self::Typewriter1947BoldRibbon => TypefaceStyle {
                stroke_width: 0.205,
                serif_len: 0.08,
                width_scale: 0.75,
                bowl_power: 2.4,
            },
            Self::LegacyBitmap11x15 => TypefaceStyle {
                stroke_width: 0.15,
                serif_len: 0.0,
                width_scale: 0.72,
                bowl_power: 3.0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TypefaceStyle {
    pub stroke_width: f64,
    pub serif_len: f64,
    pub width_scale: f64,
    pub bowl_power: f64,
}

#[derive(Clone, Copy)]
struct Seg(f64, f64, f64, f64);

#[derive(Clone, Copy)]
struct ArcDef {
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    theta0: f64,
    theta1: f64,
}

#[derive(Clone, Copy)]
struct SerifCap {
    x: f64,
    y: f64,
    left: f64,
    right: f64,
}

struct GlyphSpec {
    segs: &'static [Seg],
    arcs: &'static [ArcDef],
    serifs: &'static [SerifCap],
}

#[inline]
fn dist_to_segment(px: f64, py: f64, s: Seg) -> f64 {
    let dx = s.2 - s.0;
    let dy = s.3 - s.1;
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-12 {
        return ((px - s.0).powi(2) + (py - s.1).powi(2)).sqrt();
    }
    let t = (((px - s.0) * dx + (py - s.1) * dy) / l2).clamp(0.0, 1.0);
    let qx = s.0 + t * dx;
    let qy = s.1 + t * dy;
    ((px - qx).powi(2) + (py - qy).powi(2)).sqrt()
}

/// Approximate distance from `(px, py)` to a superellipse arc via piecewise sampling.
fn dist_to_arc(px: f64, py: f64, a: ArcDef, bowl_power: f64) -> f64 {
    const STEPS: usize = 16;
    let exp = 2.0 / bowl_power.clamp(1.6, 5.0);
    let sample_pt = |t: f64| -> (f64, f64) {
        let th = a.theta0 + (a.theta1 - a.theta0) * t;
        let ct = th.cos();
        let st = th.sin();
        let sx = ct.signum() * ct.abs().powf(exp);
        let sy = st.signum() * st.abs().powf(exp);
        (a.cx + a.rx * sx, a.cy + a.ry * sy)
    };
    let mut best = f64::INFINITY;
    let mut prev = sample_pt(0.0);
    for i in 1..=STEPS {
        let cur = sample_pt((i as f64) / (STEPS as f64));
        let d = dist_to_segment(px, py, Seg(prev.0, prev.1, cur.0, cur.1));
        if d < best {
            best = d;
        }
        prev = cur;
    }
    best
}

fn glyph_spec(ch: char) -> GlyphSpec {
    const EMPTY_S: &[Seg] = &[];
    const EMPTY_A: &[ArcDef] = &[];
    const EMPTY_C: &[SerifCap] = &[];
    match ch.to_ascii_uppercase() {
        'A' => GlyphSpec {
            segs: &[
                Seg(0.10, 0.94, 0.50, 0.06),
                Seg(0.90, 0.94, 0.50, 0.06),
                Seg(0.24, 0.64, 0.76, 0.64),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.10,
                    y: 0.94,
                    left: 0.8,
                    right: 0.9,
                },
                SerifCap {
                    x: 0.90,
                    y: 0.94,
                    left: 0.9,
                    right: 0.8,
                },
            ],
        },
        'B' => GlyphSpec {
            segs: &[
                Seg(0.18, 0.06, 0.18, 0.94),
                Seg(0.18, 0.06, 0.56, 0.06),
                Seg(0.18, 0.48, 0.58, 0.48),
                Seg(0.18, 0.94, 0.58, 0.94),
            ],
            arcs: &[
                ArcDef {
                    cx: 0.56,
                    cy: 0.27,
                    rx: 0.28,
                    ry: 0.21,
                    theta0: -0.5 * PI,
                    theta1: 0.5 * PI,
                },
                ArcDef {
                    cx: 0.58,
                    cy: 0.71,
                    rx: 0.30,
                    ry: 0.23,
                    theta0: -0.5 * PI,
                    theta1: 0.5 * PI,
                },
            ],
            serifs: &[
                SerifCap {
                    x: 0.18,
                    y: 0.06,
                    left: 1.0,
                    right: 0.2,
                },
                SerifCap {
                    x: 0.18,
                    y: 0.94,
                    left: 1.0,
                    right: 0.2,
                },
            ],
        },
        'C' => GlyphSpec {
            segs: EMPTY_S,
            arcs: &[ArcDef {
                cx: 0.53,
                cy: 0.50,
                rx: 0.38,
                ry: 0.44,
                theta0: 0.18 * PI,
                theta1: 1.82 * PI,
            }],
            serifs: &[SerifCap {
                x: 0.85,
                y: 0.24,
                left: 0.0,
                right: 0.0,
            }],
        },
        'D' => GlyphSpec {
            segs: &[
                Seg(0.18, 0.06, 0.18, 0.94),
                Seg(0.18, 0.06, 0.46, 0.06),
                Seg(0.18, 0.94, 0.46, 0.94),
            ],
            arcs: &[ArcDef {
                cx: 0.46,
                cy: 0.50,
                rx: 0.42,
                ry: 0.44,
                theta0: -0.5 * PI,
                theta1: 0.5 * PI,
            }],
            serifs: &[
                SerifCap {
                    x: 0.18,
                    y: 0.06,
                    left: 1.0,
                    right: 0.2,
                },
                SerifCap {
                    x: 0.18,
                    y: 0.94,
                    left: 1.0,
                    right: 0.2,
                },
            ],
        },
        'E' => GlyphSpec {
            segs: &[
                Seg(0.18, 0.06, 0.18, 0.94),
                Seg(0.18, 0.06, 0.86, 0.06),
                Seg(0.18, 0.49, 0.74, 0.49),
                Seg(0.18, 0.94, 0.86, 0.94),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.18,
                    y: 0.06,
                    left: 0.9,
                    right: 0.0,
                },
                SerifCap {
                    x: 0.18,
                    y: 0.94,
                    left: 0.9,
                    right: 0.0,
                },
            ],
        },
        'F' => GlyphSpec {
            segs: &[
                Seg(0.18, 0.06, 0.18, 0.94),
                Seg(0.18, 0.06, 0.86, 0.06),
                Seg(0.18, 0.49, 0.74, 0.49),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.18,
                    y: 0.06,
                    left: 0.9,
                    right: 0.0,
                },
                SerifCap {
                    x: 0.18,
                    y: 0.94,
                    left: 1.0,
                    right: 1.0,
                },
            ],
        },
        'G' => GlyphSpec {
            segs: &[Seg(0.56, 0.52, 0.88, 0.52), Seg(0.88, 0.52, 0.88, 0.86)],
            arcs: &[ArcDef {
                cx: 0.52,
                cy: 0.50,
                rx: 0.38,
                ry: 0.44,
                theta0: 0.18 * PI,
                theta1: 1.82 * PI,
            }],
            serifs: EMPTY_C,
        },
        'H' => GlyphSpec {
            segs: &[
                Seg(0.16, 0.06, 0.16, 0.94),
                Seg(0.84, 0.06, 0.84, 0.94),
                Seg(0.16, 0.49, 0.84, 0.49),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.16,
                    y: 0.06,
                    left: 0.9,
                    right: 0.9,
                },
                SerifCap {
                    x: 0.84,
                    y: 0.06,
                    left: 0.9,
                    right: 0.9,
                },
                SerifCap {
                    x: 0.16,
                    y: 0.94,
                    left: 0.9,
                    right: 0.9,
                },
                SerifCap {
                    x: 0.84,
                    y: 0.94,
                    left: 0.9,
                    right: 0.9,
                },
            ],
        },
        'I' => GlyphSpec {
            segs: &[
                Seg(0.50, 0.06, 0.50, 0.94),
                Seg(0.24, 0.06, 0.76, 0.06),
                Seg(0.24, 0.94, 0.76, 0.94),
            ],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        'J' => GlyphSpec {
            segs: &[Seg(0.72, 0.06, 0.72, 0.70)],
            arcs: &[ArcDef {
                cx: 0.46,
                cy: 0.70,
                rx: 0.26,
                ry: 0.24,
                theta0: 0.0,
                theta1: 0.95 * PI,
            }],
            serifs: &[SerifCap {
                x: 0.72,
                y: 0.06,
                left: 1.0,
                right: 1.0,
            }],
        },
        'K' => GlyphSpec {
            segs: &[
                Seg(0.18, 0.06, 0.18, 0.94),
                Seg(0.86, 0.06, 0.20, 0.54),
                Seg(0.38, 0.42, 0.88, 0.94),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.18,
                    y: 0.06,
                    left: 0.9,
                    right: 0.9,
                },
                SerifCap {
                    x: 0.18,
                    y: 0.94,
                    left: 0.9,
                    right: 0.9,
                },
                SerifCap {
                    x: 0.86,
                    y: 0.06,
                    left: 0.6,
                    right: 0.6,
                },
                SerifCap {
                    x: 0.88,
                    y: 0.94,
                    left: 0.6,
                    right: 0.6,
                },
            ],
        },
        'L' => GlyphSpec {
            segs: &[Seg(0.20, 0.06, 0.20, 0.94), Seg(0.20, 0.94, 0.86, 0.94)],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.20,
                    y: 0.06,
                    left: 1.0,
                    right: 1.0,
                },
                SerifCap {
                    x: 0.20,
                    y: 0.94,
                    left: 0.9,
                    right: 0.0,
                },
            ],
        },
        'M' => GlyphSpec {
            segs: &[
                Seg(0.12, 0.94, 0.14, 0.06),
                Seg(0.14, 0.06, 0.50, 0.72),
                Seg(0.50, 0.72, 0.86, 0.06),
                Seg(0.86, 0.06, 0.88, 0.94),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.14,
                    y: 0.06,
                    left: 0.8,
                    right: 0.4,
                },
                SerifCap {
                    x: 0.86,
                    y: 0.06,
                    left: 0.4,
                    right: 0.8,
                },
                SerifCap {
                    x: 0.12,
                    y: 0.94,
                    left: 0.8,
                    right: 0.8,
                },
                SerifCap {
                    x: 0.88,
                    y: 0.94,
                    left: 0.8,
                    right: 0.8,
                },
            ],
        },
        'N' => GlyphSpec {
            segs: &[
                Seg(0.16, 0.94, 0.16, 0.06),
                Seg(0.16, 0.06, 0.84, 0.94),
                Seg(0.84, 0.94, 0.84, 0.06),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.16,
                    y: 0.06,
                    left: 0.9,
                    right: 0.4,
                },
                SerifCap {
                    x: 0.84,
                    y: 0.06,
                    left: 0.9,
                    right: 0.9,
                },
                SerifCap {
                    x: 0.16,
                    y: 0.94,
                    left: 0.9,
                    right: 0.9,
                },
            ],
        },
        'O' => GlyphSpec {
            segs: EMPTY_S,
            arcs: &[ArcDef {
                cx: 0.50,
                cy: 0.50,
                rx: 0.38,
                ry: 0.44,
                theta0: 0.0,
                theta1: 2.0 * PI,
            }],
            serifs: EMPTY_C,
        },
        'P' => GlyphSpec {
            segs: &[
                Seg(0.18, 0.06, 0.18, 0.94),
                Seg(0.18, 0.06, 0.56, 0.06),
                Seg(0.18, 0.52, 0.56, 0.52),
            ],
            arcs: &[ArcDef {
                cx: 0.56,
                cy: 0.29,
                rx: 0.30,
                ry: 0.23,
                theta0: -0.5 * PI,
                theta1: 0.5 * PI,
            }],
            serifs: &[
                SerifCap {
                    x: 0.18,
                    y: 0.06,
                    left: 0.9,
                    right: 0.0,
                },
                SerifCap {
                    x: 0.18,
                    y: 0.94,
                    left: 1.0,
                    right: 1.0,
                },
            ],
        },
        'Q' => GlyphSpec {
            segs: &[Seg(0.54, 0.68, 0.90, 0.98)],
            arcs: &[ArcDef {
                cx: 0.50,
                cy: 0.48,
                rx: 0.38,
                ry: 0.42,
                theta0: 0.0,
                theta1: 2.0 * PI,
            }],
            serifs: EMPTY_C,
        },
        'R' => GlyphSpec {
            segs: &[
                Seg(0.18, 0.06, 0.18, 0.94),
                Seg(0.18, 0.06, 0.56, 0.06),
                Seg(0.18, 0.50, 0.56, 0.50),
                Seg(0.50, 0.50, 0.88, 0.94),
            ],
            arcs: &[ArcDef {
                cx: 0.56,
                cy: 0.28,
                rx: 0.30,
                ry: 0.22,
                theta0: -0.5 * PI,
                theta1: 0.5 * PI,
            }],
            serifs: &[
                SerifCap {
                    x: 0.18,
                    y: 0.06,
                    left: 0.9,
                    right: 0.0,
                },
                SerifCap {
                    x: 0.18,
                    y: 0.94,
                    left: 1.0,
                    right: 1.0,
                },
                SerifCap {
                    x: 0.88,
                    y: 0.94,
                    left: 0.5,
                    right: 0.7,
                },
            ],
        },
        'S' => GlyphSpec {
            segs: &[Seg(0.32, 0.47, 0.68, 0.53)],
            arcs: &[
                ArcDef {
                    cx: 0.50,
                    cy: 0.27,
                    rx: 0.31,
                    ry: 0.21,
                    theta0: 0.62 * PI,
                    theta1: 1.96 * PI,
                },
                ArcDef {
                    cx: 0.50,
                    cy: 0.73,
                    rx: 0.33,
                    ry: 0.21,
                    theta0: -0.38 * PI,
                    theta1: 0.96 * PI,
                },
            ],
            serifs: EMPTY_C,
        },
        'T' => GlyphSpec {
            segs: &[Seg(0.10, 0.06, 0.90, 0.06), Seg(0.50, 0.06, 0.50, 0.94)],
            arcs: EMPTY_A,
            serifs: &[SerifCap {
                x: 0.50,
                y: 0.94,
                left: 1.2,
                right: 1.2,
            }],
        },
        'U' => GlyphSpec {
            segs: &[Seg(0.16, 0.06, 0.16, 0.64), Seg(0.84, 0.06, 0.84, 0.64)],
            arcs: &[ArcDef {
                cx: 0.50,
                cy: 0.64,
                rx: 0.34,
                ry: 0.30,
                theta0: 0.0,
                theta1: PI,
            }],
            serifs: &[
                SerifCap {
                    x: 0.16,
                    y: 0.06,
                    left: 0.9,
                    right: 0.9,
                },
                SerifCap {
                    x: 0.84,
                    y: 0.06,
                    left: 0.9,
                    right: 0.9,
                },
            ],
        },
        'V' => GlyphSpec {
            segs: &[Seg(0.12, 0.06, 0.50, 0.94), Seg(0.88, 0.06, 0.50, 0.94)],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.12,
                    y: 0.06,
                    left: 0.8,
                    right: 0.8,
                },
                SerifCap {
                    x: 0.88,
                    y: 0.06,
                    left: 0.8,
                    right: 0.8,
                },
            ],
        },
        'W' => GlyphSpec {
            segs: &[
                Seg(0.08, 0.06, 0.28, 0.94),
                Seg(0.28, 0.94, 0.50, 0.30),
                Seg(0.50, 0.30, 0.72, 0.94),
                Seg(0.72, 0.94, 0.92, 0.06),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.08,
                    y: 0.06,
                    left: 0.6,
                    right: 0.6,
                },
                SerifCap {
                    x: 0.92,
                    y: 0.06,
                    left: 0.6,
                    right: 0.6,
                },
            ],
        },
        'X' => GlyphSpec {
            segs: &[Seg(0.14, 0.06, 0.86, 0.94), Seg(0.86, 0.06, 0.14, 0.94)],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.14,
                    y: 0.06,
                    left: 0.7,
                    right: 0.7,
                },
                SerifCap {
                    x: 0.86,
                    y: 0.06,
                    left: 0.7,
                    right: 0.7,
                },
                SerifCap {
                    x: 0.14,
                    y: 0.94,
                    left: 0.7,
                    right: 0.7,
                },
                SerifCap {
                    x: 0.86,
                    y: 0.94,
                    left: 0.7,
                    right: 0.7,
                },
            ],
        },
        'Y' => GlyphSpec {
            segs: &[
                Seg(0.12, 0.06, 0.50, 0.52),
                Seg(0.88, 0.06, 0.50, 0.52),
                Seg(0.50, 0.52, 0.50, 0.94),
            ],
            arcs: EMPTY_A,
            serifs: &[
                SerifCap {
                    x: 0.12,
                    y: 0.06,
                    left: 0.7,
                    right: 0.7,
                },
                SerifCap {
                    x: 0.88,
                    y: 0.06,
                    left: 0.7,
                    right: 0.7,
                },
                SerifCap {
                    x: 0.50,
                    y: 0.94,
                    left: 1.1,
                    right: 1.1,
                },
            ],
        },
        'Z' => GlyphSpec {
            segs: &[
                Seg(0.14, 0.06, 0.86, 0.06),
                Seg(0.86, 0.06, 0.14, 0.94),
                Seg(0.14, 0.94, 0.86, 0.94),
            ],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        '0' => GlyphSpec {
            segs: EMPTY_S,
            arcs: &[ArcDef {
                cx: 0.50,
                cy: 0.50,
                rx: 0.32,
                ry: 0.44,
                theta0: 0.0,
                theta1: 2.0 * PI,
            }],
            serifs: EMPTY_C,
        },
        '1' => GlyphSpec {
            segs: &[
                Seg(0.50, 0.06, 0.50, 0.94),
                Seg(0.28, 0.22, 0.50, 0.06),
                Seg(0.24, 0.94, 0.78, 0.94),
            ],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        '2' => GlyphSpec {
            segs: &[Seg(0.80, 0.36, 0.18, 0.94), Seg(0.18, 0.94, 0.84, 0.94)],
            arcs: &[ArcDef {
                cx: 0.50,
                cy: 0.28,
                rx: 0.30,
                ry: 0.22,
                theta0: -PI,
                theta1: 0.12 * PI,
            }],
            serifs: EMPTY_C,
        },
        '3' => GlyphSpec {
            segs: &[Seg(0.42, 0.48, 0.58, 0.48)],
            arcs: &[
                ArcDef {
                    cx: 0.50,
                    cy: 0.27,
                    rx: 0.30,
                    ry: 0.21,
                    theta0: -0.92 * PI,
                    theta1: 0.50 * PI,
                },
                ArcDef {
                    cx: 0.50,
                    cy: 0.72,
                    rx: 0.32,
                    ry: 0.22,
                    theta0: -0.50 * PI,
                    theta1: 0.95 * PI,
                },
            ],
            serifs: EMPTY_C,
        },
        '4' => GlyphSpec {
            segs: &[
                Seg(0.68, 0.06, 0.68, 0.94),
                Seg(0.68, 0.06, 0.14, 0.68),
                Seg(0.14, 0.68, 0.88, 0.68),
            ],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        '5' => GlyphSpec {
            segs: &[
                Seg(0.80, 0.06, 0.24, 0.06),
                Seg(0.24, 0.06, 0.22, 0.46),
                Seg(0.22, 0.46, 0.56, 0.44),
            ],
            arcs: &[ArcDef {
                cx: 0.50,
                cy: 0.69,
                rx: 0.32,
                ry: 0.25,
                theta0: -0.55 * PI,
                theta1: 0.96 * PI,
            }],
            serifs: EMPTY_C,
        },
        '6' => GlyphSpec {
            segs: &[Seg(0.20, 0.66, 0.20, 0.36)],
            arcs: &[
                ArcDef {
                    cx: 0.50,
                    cy: 0.69,
                    rx: 0.31,
                    ry: 0.25,
                    theta0: 0.0,
                    theta1: 2.0 * PI,
                },
                ArcDef {
                    cx: 0.52,
                    cy: 0.36,
                    rx: 0.32,
                    ry: 0.30,
                    theta0: 1.0 * PI,
                    theta1: 1.85 * PI,
                },
            ],
            serifs: EMPTY_C,
        },
        '7' => GlyphSpec {
            segs: &[Seg(0.16, 0.06, 0.84, 0.06), Seg(0.84, 0.06, 0.34, 0.94)],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        '8' => GlyphSpec {
            segs: EMPTY_S,
            arcs: &[
                ArcDef {
                    cx: 0.50,
                    cy: 0.27,
                    rx: 0.26,
                    ry: 0.21,
                    theta0: 0.0,
                    theta1: 2.0 * PI,
                },
                ArcDef {
                    cx: 0.50,
                    cy: 0.72,
                    rx: 0.31,
                    ry: 0.22,
                    theta0: 0.0,
                    theta1: 2.0 * PI,
                },
            ],
            serifs: EMPTY_C,
        },
        '9' => GlyphSpec {
            segs: &[Seg(0.80, 0.34, 0.80, 0.64)],
            arcs: &[
                ArcDef {
                    cx: 0.50,
                    cy: 0.30,
                    rx: 0.30,
                    ry: 0.24,
                    theta0: 0.0,
                    theta1: 2.0 * PI,
                },
                ArcDef {
                    cx: 0.48,
                    cy: 0.64,
                    rx: 0.32,
                    ry: 0.30,
                    theta0: 0.0,
                    theta1: 0.85 * PI,
                },
            ],
            serifs: EMPTY_C,
        },
        '.' => GlyphSpec {
            segs: &[Seg(0.49, 0.87, 0.51, 0.91)],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        ',' => GlyphSpec {
            segs: &[Seg(0.54, 0.82, 0.42, 0.99)],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        '"' => GlyphSpec {
            segs: &[Seg(0.34, 0.06, 0.32, 0.32), Seg(0.66, 0.06, 0.64, 0.32)],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        '\'' => GlyphSpec {
            segs: &[Seg(0.50, 0.06, 0.48, 0.32)],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        '-' => GlyphSpec {
            segs: &[Seg(0.20, 0.50, 0.80, 0.50)],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        '(' => GlyphSpec {
            segs: EMPTY_S,
            arcs: &[ArcDef {
                cx: 0.72,
                cy: 0.50,
                rx: 0.30,
                ry: 0.46,
                theta0: 0.60 * PI,
                theta1: 1.40 * PI,
            }],
            serifs: EMPTY_C,
        },
        ')' => GlyphSpec {
            segs: EMPTY_S,
            arcs: &[ArcDef {
                cx: 0.28,
                cy: 0.50,
                rx: 0.30,
                ry: 0.46,
                theta0: -0.40 * PI,
                theta1: 0.40 * PI,
            }],
            serifs: EMPTY_C,
        },
        '/' => GlyphSpec {
            segs: &[Seg(0.76, 0.06, 0.24, 0.94)],
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
        _ => GlyphSpec {
            segs: EMPTY_S,
            arcs: EMPTY_A,
            serifs: EMPTY_C,
        },
    }
}

/// Evaluate antialiased ink coverage in `[0.0, 1.0]` at normalized glyph coordinate `(u, v)`.
#[inline]
fn sample_vector_glyph_ink(ch: char, u: f64, v: f64, style: TypefaceStyle, aa: f64) -> f64 {
    if ch == ' ' || !(-0.25..=1.25).contains(&u) || !(-0.25..=1.25).contains(&v) {
        return 0.0;
    }
    let spec = glyph_spec(ch);
    let mut best = f64::INFINITY;
    for &s in spec.segs {
        let d = dist_to_segment(u, v, s);
        if d < best {
            best = d;
        }
    }
    for &a in spec.arcs {
        let d = dist_to_arc(u, v, a, style.bowl_power);
        if d < best {
            best = d;
        }
    }
    if style.serif_len > 0.0 {
        for &cap in spec.serifs {
            if cap.left > 0.0 || cap.right > 0.0 {
                let d = dist_to_segment(
                    u,
                    v,
                    Seg(
                        cap.x - style.serif_len * cap.left,
                        cap.y,
                        cap.x + style.serif_len * cap.right,
                        cap.y,
                    ),
                );
                if d < best {
                    best = d;
                }
            }
        }
    }
    let half_w = 0.5 * style.stroke_width;
    // Period / comma get slightly thicker dot presence so they match ribbon ink.
    let eff_half = if ch == '.' { half_w * 1.15 } else { half_w };
    ((eff_half + aa - best) / (2.0 * aa.max(0.015))).clamp(0.0, 1.0)
}

/// Render an unblurred phrase with an explicit glyph `width_ratio` in `[0.35, 0.95]`.
pub fn render_sharp_phrase_ink_with_width(
    text: &str,
    family: TypefaceFamily,
    pitch_px: f64,
    height_px: f64,
    width_ratio: f64,
    pad_x: usize,
    pad_y: usize,
    local_slope: f64,
) -> (u32, u32, Vec<f64>) {
    let eff_wr = width_ratio.clamp(0.35, 0.95);
    if family == TypefaceFamily::LegacyBitmap11x15 {
        let p = ForwardOpticsParams {
            char_pitch_px: pitch_px.max(2.0),
            char_height_px: height_px.max(3.0),
            glyph_width_ratio: eff_wr,
            psf_sigma_x: 0.0,
            psf_sigma_y: 0.0,
            local_slope,
        };
        let (lw, lh, gray) = render_phrase_gray(text, &p);
        let lwi = lw as usize;
        let lhi = lh as usize;
        let inner_w = (text.chars().count().max(1) as f64 * pitch_px).ceil() as usize;
        let w = (inner_w + 2 * pad_x).max(4);
        let max_shear = (inner_w as f64 * local_slope.abs()).ceil() as usize;
        let h = (height_px.ceil() as usize + 2 * pad_y + max_shear).max(4);
        let mut ink = vec![0.0f64; w * h];
        let ox = ((w as isize) - (lwi as isize)) / 2;
        let oy = ((h as isize) - (lhi as isize)) / 2;
        for y in 0..lhi {
            let dy = y as isize + oy;
            if dy < 0 || dy >= h as isize {
                continue;
            }
            for x in 0..lwi {
                let dx = x as isize + ox;
                if dx < 0 || dx >= w as isize {
                    continue;
                }
                ink[(dy as usize) * w + (dx as usize)] = (1.0 - gray[y * lwi + x]).clamp(0.0, 1.0);
            }
        }
        return (w as u32, h as u32, ink);
    }

    let style = family.style();
    let chars: Vec<char> = text.chars().collect();
    let n_ch = chars.len().max(1);
    let pitch = pitch_px.max(2.0);
    let ch_h = height_px.max(3.0);
    let glyph_w = (pitch * eff_wr).max(1.5);
    let raw_w = (n_ch as f64) * pitch;
    let max_shear = (raw_w * local_slope.abs()).ceil() as usize;
    let w = (raw_w.ceil() as usize + 2 * pad_x).max(4);
    let h = (ch_h.ceil() as usize + 2 * pad_y + max_shear).max(4);
    let mid_x = 0.5 * (w as f64);
    let base_y0 = (pad_y as f64) + 0.5 * (max_shear as f64);
    let aa = (0.65 / ch_h.min(glyph_w)).clamp(0.02, 0.09);

    let mut ink = vec![0.0f64; w * h];
    for (ci, &ch) in chars.iter().enumerate() {
        if ch == ' ' {
            continue;
        }
        let cell_x0 = (pad_x as f64) + (ci as f64) * pitch + 0.5 * (pitch - glyph_w);
        let cell_cx = cell_x0 + 0.5 * glyph_w;
        let cell_y0 = base_y0 + local_slope * (cell_cx - mid_x);
        let margin = (style.serif_len + style.stroke_width).max(0.2);
        let x0 = (cell_x0 - margin * glyph_w).floor().max(0.0) as usize;
        let x1 = (cell_x0 + (1.0 + margin) * glyph_w).ceil().min(w as f64) as usize;
        let y0 = (cell_y0 - margin * ch_h).floor().max(0.0) as usize;
        let y1 = (cell_y0 + (1.0 + margin) * ch_h).ceil().min(h as f64) as usize;

        for y in y0..y1 {
            let v = ((y as f64) + 0.5 - cell_y0) / ch_h;
            let row = y * w;
            for x in x0..x1 {
                let u = ((x as f64) + 0.5 - cell_x0) / glyph_w;
                let cov = sample_vector_glyph_ink(ch, u, v, style, aa);
                if cov > ink[row + x] {
                    ink[row + x] = cov;
                }
            }
        }
    }
    (w as u32, h as u32, ink)
}

/// Render an unblurred phrase as positive ink density `[0.0, 1.0]` (`0.0` = paper, `1.0` = ink).
pub fn render_sharp_phrase_ink(
    text: &str,
    family: TypefaceFamily,
    pitch_px: f64,
    height_px: f64,
    pad_x: usize,
    pad_y: usize,
    local_slope: f64,
) -> (u32, u32, Vec<f64>) {
    render_sharp_phrase_ink_with_width(
        text,
        family,
        pitch_px,
        height_px,
        family.style().width_scale,
        pad_x,
        pad_y,
        local_slope,
    )
}

/// Render a single isolated character centered inside a padded canvas with explicit `width_ratio`.
pub fn render_sharp_single_char_ink_with_width(
    ch: char,
    family: TypefaceFamily,
    pitch_px: f64,
    height_px: f64,
    width_ratio: f64,
    pad_x: usize,
    pad_y: usize,
) -> (u32, u32, Vec<f64>) {
    let eff_wr = width_ratio.clamp(0.35, 0.95);
    if family == TypefaceFamily::LegacyBitmap11x15 {
        let p = ForwardOpticsParams {
            char_pitch_px: pitch_px.max(2.0),
            char_height_px: height_px.max(3.0),
            glyph_width_ratio: eff_wr,
            psf_sigma_x: 0.0,
            psf_sigma_y: 0.0,
            local_slope: 0.0,
        };
        let (lw, lh, tpl) = render_single_char_template(ch, &p);
        let lwi = lw as usize;
        let lhi = lh as usize;
        let w = (pitch_px.ceil() as usize + 2 * pad_x).max(4);
        let h = (height_px.ceil() as usize + 2 * pad_y).max(4);
        let min_v = tpl.iter().copied().fold(f32::INFINITY, f32::min);
        let max_v = tpl.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let span = (max_v - min_v).max(1e-6);
        let mut ink = vec![0.0f64; w * h];
        let ox = ((w as isize) - (lwi as isize)) / 2;
        let oy = ((h as isize) - (lhi as isize)) / 2;
        for y in 0..lhi {
            let dy = y as isize + oy;
            if dy < 0 || dy >= h as isize {
                continue;
            }
            for x in 0..lwi {
                let dx = x as isize + ox;
                if dx < 0 || dx >= w as isize {
                    continue;
                }
                ink[(dy as usize) * w + (dx as usize)] =
                    ((max_v - tpl[y * lwi + x]) / span).clamp(0.0, 1.0) as f64;
            }
        }
        return (w as u32, h as u32, ink);
    }

    let s = ch.to_string();
    render_sharp_phrase_ink_with_width(&s, family, pitch_px, height_px, eff_wr, pad_x, pad_y, 0.0)
}

/// Render a single isolated character centered inside a padded canvas (positive ink `[0.0, 1.0]`).
pub fn render_sharp_single_char_ink(
    ch: char,
    family: TypefaceFamily,
    pitch_px: f64,
    height_px: f64,
    pad_x: usize,
    pad_y: usize,
) -> (u32, u32, Vec<f64>) {
    render_sharp_single_char_ink_with_width(
        ch,
        family,
        pitch_px,
        height_px,
        family.style().width_scale,
        pad_x,
        pad_y,
    )
}
