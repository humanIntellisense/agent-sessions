//! Fit the theme's 24-bit colours to what the terminal can show. A terminal that does not
//! understand 24-bit colour codes reads them as unrelated basic colours (JuiceSSH, sending
//! TERM=linux, paints the whole screen teal with black text), so unless the terminal says it
//! supports them the frame is converted to the nearest colours of the 256-colour palette. There
//! is no 16-colour mode: crossterm writes even the basic colours as 256-colour codes.
use super::ui::theme;
use ratatui::buffer::Buffer;

/// #262626: the selection colour may round to the background's grey (234), so it gets the next
/// grey up: a little lighter than the background.
const SEL_256: u8 = 235;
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

    pub fn from_env(colorterm: Option<&str>) -> Depth {
        match colorterm.unwrap_or("").to_ascii_lowercase().as_str() {
            "truecolor" | "24bit" => Depth::TrueColor,
            _ => Depth::Ansi256,
        }
    }
}

/// Convert every 24-bit colour in the frame to one the terminal understands.
pub fn adapt(buf: &mut Buffer, depth: Depth) {
    if depth == Depth::TrueColor {
        return;
    }
    for cell in buf.content.iter_mut() {
        cell.fg = convert(cell.fg, depth);
        cell.bg = convert(cell.bg, depth);
    }
}

pub fn convert(c: Color, depth: Depth) -> Color {
    match (c, depth) {
        (theme::SEL, Depth::Ansi256) => Color::Indexed(SEL_256),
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
    fn selected_row_is_a_little_lighter_than_background() {
        let (Color::Rgb(br, bg, bb), Color::Rgb(sr, sg, sb)) = (theme::BG, theme::SEL) else { panic!("rgb theme") };
        for (b, s) in [(br, sr), (bg, sg), (bb, sb)] {
            assert!(s > b && s - b <= 16, "each channel a little lighter: {b} -> {s}");
        }
        // 256 colours: greys 232..=255 get lighter as the index grows
        let (Color::Indexed(b256), Color::Indexed(s256)) =
            (convert(theme::BG, Depth::Ansi256), convert(theme::SEL, Depth::Ansi256))
        else {
            panic!("indexed")
        };
        assert!(s256 > b256, "{b256} -> {s256}");
    }

    #[test]
    fn selected_row_stays_distinct_from_background() {
        let (bg, sel) = (convert(theme::BG, Depth::Ansi256), convert(theme::SEL, Depth::Ansi256));
        assert_ne!(bg, sel);
        assert_eq!(sel, Color::Indexed(SEL_256));
    }

    #[test]
    fn adapt_rewrites_every_cell() {
        let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 3, 1));
        for c in buf.content.iter_mut() {
            c.bg = theme::BG;
            c.fg = theme::PURPLE;
        }
        adapt(&mut buf, Depth::Ansi256);
        assert!(buf.content.iter().all(|c| matches!((c.bg, c.fg), (Color::Indexed(_), Color::Indexed(_)))));
        let mut tc = Buffer::empty(ratatui::layout::Rect::new(0, 0, 1, 1));
        tc.content[0].bg = theme::BG;
        adapt(&mut tc, Depth::TrueColor);
        assert_eq!(tc.content[0].bg, theme::BG);
    }
}
