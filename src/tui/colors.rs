//! Fit the theme's 24-bit colours to what the terminal can show. A terminal that does not
//! understand 24-bit colour codes reads them as unrelated basic colours (JuiceSSH, sending
//! TERM=linux, paints the whole screen teal with black text), so unless the terminal says it
//! supports them the frame is converted to the nearest colours of the 256-colour palette. There
//! is no 16-colour mode: crossterm writes even the basic colours as 256-colour codes.
use super::ui::Theme;
use ratatui::buffer::Buffer;
use ratatui::style::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    TrueColor,
    Ansi256,
}

impl Depth {
    pub fn detect() -> Depth {
        Depth::from_env(std::env::var("COLORTERM").ok().as_deref())
    }

    /// From the `ui.colors` setting: "truecolor", "256", or "auto" (ask the terminal).
    pub fn from_setting(setting: &str) -> Depth {
        match setting {
            "truecolor" => Depth::TrueColor,
            "256" => Depth::Ansi256,
            _ => Depth::detect(),
        }
    }

    pub fn from_env(colorterm: Option<&str>) -> Depth {
        match colorterm.unwrap_or("").to_ascii_lowercase().as_str() {
            "truecolor" | "24bit" => Depth::TrueColor,
            _ => Depth::Ansi256,
        }
    }
}

/// Convert every 24-bit colour in the frame to one the terminal understands.
pub fn adapt(buf: &mut Buffer, depth: Depth, theme: &Theme) {
    if depth == Depth::TrueColor {
        return;
    }
    for cell in buf.content.iter_mut() {
        cell.fg = convert(cell.fg, depth, theme);
        cell.bg = convert(cell.bg, depth, theme);
    }
}

/// The selected row's colour with 256 colours. The selection is meant to be a subtle step from the
/// background; on the grey ramp (or when both round to the same colour) it becomes the background's
/// neighbouring grey in the selection's direction, so it neither vanishes nor jumps.
fn selected_256(theme: &Theme) -> Option<u8> {
    let (Color::Rgb(sr, sg, sb), Color::Rgb(br, bgg, bb)) = (theme.selected, theme.background) else { return None };
    let (sel, bg) = (to_256(sr, sg, sb), to_256(br, bgg, bb));
    let grey = |i: u8| i >= 232;
    if sel != bg && !(grey(sel) && grey(bg)) {
        return Some(sel);
    }
    let lighter = (sr as u16 + sg as u16 + sb as u16) >= (br as u16 + bgg as u16 + bb as u16);
    Some(match (grey(bg), lighter) {
        (true, true) if bg < 255 => bg + 1,
        (true, _) if bg > 232 => bg - 1,
        (true, _) => 233,
        (false, _) if sel != bg => sel,
        (false, true) => if bg == 16 { 232 } else { 252 },
        (false, false) => 236,
    })
}

pub fn convert(c: Color, depth: Depth, theme: &Theme) -> Color {
    match (c, depth) {
        (c, Depth::Ansi256) if c == theme.selected => selected_256(theme).map_or(c, Color::Indexed),
        (Color::Rgb(r, g, b), Depth::Ansi256) => Color::Indexed(to_256(r, g, b)),
        _ => c,
    }
}

/// Nearest entry of the xterm 256-colour palette: the 6×6×6 cube or the grey ramp.
pub fn to_256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let near = |v: u8| -> usize {
        LEVELS.iter().enumerate().min_by_key(|(_, l)| (**l as i32 - v as i32).abs()).unwrap().0
    };
    let (ri, gi, bi) = (near(r), near(g), near(b));
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let avg = (r as u32 + g as u32 + b as u32) / 3;
    let gi_ramp = if avg < 8 { 0 } else { ((avg - 8) / 10).min(23) };
    let grey = (8 + 10 * gi_ramp) as u8;
    let dist = |(x, y, z): (u8, u8, u8)| -> i32 {
        let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
        d(x, r) + d(y, g) + d(z, b)
    };
    if dist((grey, grey, grey)) < dist(cube) {
        232 + gi_ramp as u8
    } else {
        16 + 36 * ri as u8 + 6 * gi as u8 + bi as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_depth() {
        assert_eq!(Depth::from_env(Some("truecolor")), Depth::TrueColor);
        assert_eq!(Depth::from_env(Some("24bit")), Depth::TrueColor);
        assert_eq!(Depth::from_env(None), Depth::Ansi256);
        assert_eq!(Depth::from_env(Some("")), Depth::Ansi256);
    }

    #[test]
    fn maps_to_256() {
        assert_eq!(to_256(0, 0, 0), 16);
        assert_eq!(to_256(255, 255, 255), 231);
        assert_eq!(to_256(255, 0, 0), 196);
        // the dark theme background lands on a dark grey, not a colour
        let bg = to_256(0x1e, 0x1e, 0x2e);
        assert!((232..=236).contains(&bg) || bg == 17 || bg == 16, "got {bg}");
    }

    #[test]
    fn selected_256_stays_distinct_for_custom_theme() {
        let t = Theme {
            background: Color::Rgb(0x30, 0x30, 0x30),
            selected: Color::Rgb(0x31, 0x31, 0x31),
            ..Default::default()
        };
        let (bg, sel) = (convert(t.background, Depth::Ansi256, &t), convert(t.selected, Depth::Ansi256, &t));
        assert_ne!(bg, sel, "same grey would hide the selection");
        let (Color::Indexed(b), Color::Indexed(s)) = (bg, sel) else { panic!() };
        assert_eq!(s, b + 1);
    }

    #[test]
    fn selected_row_is_a_little_lighter_than_background() {
        let theme = Theme::default();
        let (Color::Rgb(br, bg, bb), Color::Rgb(sr, sg, sb)) = (theme.background, theme.selected) else { panic!("rgb theme") };
        for (b, s) in [(br, sr), (bg, sg), (bb, sb)] {
            assert!(s > b && s - b <= 16, "each channel a little lighter: {b} -> {s}");
        }
        // 256 colours: greys 232..=255 get lighter as the index grows
        let (Color::Indexed(b256), Color::Indexed(s256)) =
            (convert(theme.background, Depth::Ansi256, &theme), convert(theme.selected, Depth::Ansi256, &theme))
        else {
            panic!("indexed")
        };
        assert!(s256 > b256, "{b256} -> {s256}");
    }

    #[test]
    fn selected_row_stays_distinct_from_background() {
        let theme = Theme::default();
        let (bg, sel) = (convert(theme.background, Depth::Ansi256, &theme), convert(theme.selected, Depth::Ansi256, &theme));
        assert_ne!(bg, sel);
        assert_eq!(sel, Color::Indexed(235), "same as 0.3.2");
    }

    #[test]
    fn adapt_rewrites_every_cell() {
        let theme = Theme::default();
        let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 3, 1));
        for c in buf.content.iter_mut() {
            c.bg = theme.background;
            c.fg = theme.folder;
        }
        adapt(&mut buf, Depth::Ansi256, &theme);
        assert!(buf.content.iter().all(|c| matches!((c.bg, c.fg), (Color::Indexed(_), Color::Indexed(_)))));
        let mut tc = Buffer::empty(ratatui::layout::Rect::new(0, 0, 1, 1));
        tc.content[0].bg = theme.background;
        adapt(&mut tc, Depth::TrueColor, &theme);
        assert_eq!(tc.content[0].bg, theme.background);
    }
}
