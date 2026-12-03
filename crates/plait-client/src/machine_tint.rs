//! A person's own mark for a machine: one of eight swatches, off until they
//! choose it. It is the one colour in the app that is not a state.

use crate::theme::{Palette, contrast, mix};
use serde::{Deserialize, Serialize};

/// What a tint must keep against the ground it is drawn on.
pub const TINT_CONTRAST: f64 = 3.;

/// How much of the tint a tinted chip's fill is, in 255ths: 13%.
pub const TINT_FILL_ALPHA: u32 = 0x21;

/// A swatch a machine may be given. Saved by name, so the colours may be
/// retuned without changing what a person chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tint {
    Orange,
    Clay,
    Olive,
    Lime,
    Teal,
    Slate,
    Purple,
    Stone,
}

impl Tint {
    /// Every swatch, in the order Settings shows them.
    pub const ALL: [Self; 8] = [
        Self::Orange,
        Self::Clay,
        Self::Olive,
        Self::Lime,
        Self::Teal,
        Self::Slate,
        Self::Purple,
        Self::Stone,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Orange => "Orange",
            Self::Clay => "Clay",
            Self::Olive => "Olive",
            Self::Lime => "Lime",
            Self::Teal => "Teal",
            Self::Slate => "Slate",
            Self::Purple => "Purple",
            Self::Stone => "Stone",
        }
    }

    /// The swatch on a dark ground and on a light one. Each pair is the
    /// same hue, lighter for dark grounds and deeper for light ones, and
    /// none is a state colour of the default themes.
    const fn pair(self) -> (u32, u32) {
        match self {
            Self::Orange => (0xed905a, 0xaa470e),
            Self::Clay => (0xbf8f7d, 0x84513e),
            Self::Olive => (0xbab86d, 0x6a671b),
            Self::Lime => (0x95ce64, 0x44741b),
            // The deep teal leans green: Stillwater Light's running blue is a teal.
            Self::Teal => (0x51b8aa, 0x0c7a5e),
            Self::Slate => (0x95a3bb, 0x506a7c),
            Self::Purple => (0xc594f0, 0x98389f),
            Self::Stone => (0xb1aaa0, 0x70685c),
        }
    }

    /// The swatch as drawn in the default dark or light theme.
    pub const fn swatch(self, light: bool) -> u32 {
        let (dark, deep) = self.pair();
        if light { deep } else { dark }
    }

    /// The tint for `palette`, `0xRRGGBB`. In a theme whose grounds the
    /// swatch does not stand out from, it is moved toward the theme's text
    /// until it does, so a tint is never fainter than a hint.
    pub fn color(self, palette: &Palette) -> u32 {
        let grounds = [palette.rail, palette.bg, palette.raised];
        let readable = |color: u32| {
            grounds
                .iter()
                .all(|&ground| contrast(color, ground) >= TINT_CONTRAST)
        };
        let swatch = self.swatch(palette.light);
        if readable(swatch) {
            return swatch;
        }
        (1..=10)
            .map(|step| mix(swatch, palette.strong, f64::from(step) / 10.))
            .find(|&color| readable(color))
            .unwrap_or(palette.strong)
    }

    /// The fill of a tinted chip, `0xRRGGBBAA`: 13% of the tint.
    pub fn fill(self, palette: &Palette) -> u32 {
        (self.color(palette) << 8) | TINT_FILL_ALPHA
    }
}

/// Reads a saved tint. A name this build does not know, or anything that is
/// not a name, is no tint, so a newer file or a damaged one still loads.
pub fn lenient_tint<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Tint>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{DEFAULT_DARK, DEFAULT_LIGHT, built_in};

    fn channels_apart(a: u32, b: u32) -> u32 {
        [16, 8, 0]
            .into_iter()
            .map(|shift| ((a >> shift) & 0xff).abs_diff((b >> shift) & 0xff))
            .sum()
    }

    #[test]
    fn each_swatch_keeps_three_to_one_on_the_three_grounds_in_both_defaults() {
        for palette in [DEFAULT_DARK, DEFAULT_LIGHT] {
            for tint in Tint::ALL {
                let color = tint.color(&palette);
                assert_eq!(
                    color,
                    tint.swatch(palette.light),
                    "{tint:?} is drawn as chosen"
                );
                for ground in [palette.rail, palette.bg, palette.raised] {
                    let ratio = contrast(color, ground);
                    assert!(
                        ratio >= TINT_CONTRAST,
                        "{tint:?} {color:06x} on {ground:06x}: {ratio:.2}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_swatch_is_a_state_colour_or_another_swatch() {
        for palette in [DEFAULT_DARK, DEFAULT_LIGHT] {
            let states = [
                palette.mint,
                palette.blue,
                palette.violet,
                palette.amber,
                palette.red,
            ];
            for (index, tint) in Tint::ALL.into_iter().enumerate() {
                let color = tint.color(&palette);
                for state in states {
                    assert!(
                        channels_apart(color, state) >= 40,
                        "{tint:?} {color:06x} is too near the state colour {state:06x}"
                    );
                }
                for other in &Tint::ALL[index + 1..] {
                    assert!(
                        channels_apart(color, other.color(&palette)) >= 30,
                        "{tint:?} is too near {other:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_tint_stands_out_in_every_shipped_theme() {
        for theme in built_in() {
            let palette = theme.palette;
            for tint in Tint::ALL {
                let color = tint.color(&palette);
                for ground in [palette.rail, palette.bg, palette.raised] {
                    assert!(
                        contrast(color, ground) >= TINT_CONTRAST,
                        "{}: {tint:?} {color:06x} on {ground:06x}",
                        theme.name
                    );
                }
                assert_eq!(tint.fill(&palette) >> 8, color);
                assert_eq!(tint.fill(&palette) & 0xff, TINT_FILL_ALPHA);
            }
        }
    }

    #[test]
    fn a_tint_is_saved_by_name_and_an_unknown_one_is_none() {
        #[derive(Deserialize, Serialize, Debug, PartialEq)]
        struct Entry {
            #[serde(
                default,
                deserialize_with = "lenient_tint",
                skip_serializing_if = "Option::is_none"
            )]
            tint: Option<Tint>,
        }
        let read = |text: &str| serde_json::from_str::<Entry>(text).unwrap().tint;
        assert_eq!(read(r#"{"tint":"teal"}"#), Some(Tint::Teal));
        assert_eq!(read(r#"{}"#), None);
        assert_eq!(read(r#"{"tint":null}"#), None);
        assert_eq!(read(r#"{"tint":"chartreuse"}"#), None);
        assert_eq!(read(r#"{"tint":7}"#), None);
        assert_eq!(
            serde_json::to_string(&Entry {
                tint: Some(Tint::Stone)
            })
            .unwrap(),
            r#"{"tint":"stone"}"#
        );
        assert_eq!(serde_json::to_string(&Entry { tint: None }).unwrap(), "{}");
        let labels: std::collections::BTreeSet<_> =
            Tint::ALL.into_iter().map(Tint::label).collect();
        assert_eq!(labels.len(), Tint::ALL.len());
    }
}
