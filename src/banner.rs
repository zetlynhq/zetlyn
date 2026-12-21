//! The start screen in the terminal: Zetlyn's logo (a winding path in a dark circle) drawn with
//! half blocks, so each character is two pixels, and next to it what you need: where the app is,
//! the kernel, the model, mail, the mandates. Plain text when the terminal has no colours
//! (`NO_COLOR`, or output into a file).

use std::io::IsTerminal;

/// The logo, 32 × 32 pixels, sampled from the original (`logo-512.png`): `N` the dark circle, `W`
/// the path, blank outside. Where the path opens into the background at the lower right, it stays
/// white up to the circle's edge, so the logo stays round on a dark terminal.
const LOGO: [&str; 32] = [
    "            WNNNNNNN            ",
    "         NWWWWWNNNNNNNN         ",
    "       NNNNNNWWWWNNNNNNNN       ",
    "      NNNNNNNNNWWWNNNNNNNN      ",
    "     NNNNNNNNNNNWWNNNNNNNNN     ",
    "    NNNNNNNNNNNNWWNNNNNNNNNN    ",
    "   NNNNNNNNNNNWWWWNNNNNNNNNNN   ",
    "  NNNNNNNNNNWWWWWNNNNNNNNNNNNN  ",
    "  NNNNNNNNWWWWWNNNNNNNNNNNNNNN  ",
    " NNNNNNNWWWWWNNNNNNNNNNNNNNNNNN ",
    " NNNNNNWWWWWNNNNNNNNNNNNNNNNNNN ",
    " NNNNNNWWWWWNNNNNNNNNNNNNNNNNNN ",
    "NNNNNNNWWWWWWNNNNNNNNNNNNNNNNNNN",
    "NNNNNNNNWWWWWWWNNNNNNNNNNNNNNNNN",
    "NNNNNNNNWWWWWWWWWWNNNNNNNNNNNNNN",
    "NNNNNNNNNNWWWWWWWWWWWNNNNNNNNNNN",
    "NNNNNNNNNNNNWWWWWWWWWWWNNNNNNNNN",
    "NNNNNNNNNNNNNNWWWWWWWWWWWNNNNNNN",
    "NNNNNNNNNNNNNNNNWWWWWWWWWWWNNNNN",
    "NNNNNNNNNNNNNNNNNWWWWWWWWWWWNNNN",
    " NNNNNNNNNNNNNNNNNWWWWWWWWWWWNN ",
    " NNNNNNNNNNNNNNNNNNWWWWWWWWWWNN ",
    " NNNNNNNNNNNNNNNNNNNWWWWWWWWWWN ",
    "  NNNNNNNNNNNNNNNNNNWWWWWWWWWW  ",
    "  NNNNNNNNNNNNNNNNNNNWWWWWWWWW  ",
    "   NNNNNNNNNNNNNNNNNWWWWWWWWW   ",
    "    NNNNNNNNNNNNNNNNWWWWWWWW    ",
    "     NNNNNNNNNNNNNNNWWWWWWW     ",
    "      NNNNNNNNNNNNNWWWWWWW      ",
    "       NNNNNNNNNNNWWWWWWW       ",
    "         NNNNNNNWWWWWWW         ",
    "            NNWWWWWW            ",
];

const NAVY: (u8, u8, u8) = (31, 45, 58);
const WHITE: (u8, u8, u8) = (250, 249, 245);
const SIGNAL: &str = "\x1b[38;2;220;74;32m";
const DIM: &str = "\x1b[2m";
const BOLD: &str = "\x1b[1m";
const RESET: &str = "\x1b[0m";

fn colour(c: char) -> Option<(u8, u8, u8)> {
    match c {
        'N' => Some(NAVY),
        'W' => Some(WHITE),
        _ => None,
    }
}

/// The logo as terminal lines (16 lines, 32 columns).
fn logo() -> Vec<String> {
    let rows: Vec<Vec<char>> = LOGO.iter().map(|r| r.chars().collect()).collect();
    let mut out = vec![];
    for pair in rows.chunks(2) {
        let mut line = String::new();
        for x in 0..32 {
            let top = colour(pair[0][x]);
            let bottom = pair.get(1).and_then(|r| colour(r[x]));
            match (top, bottom) {
                (None, None) => line.push(' '),
                (Some(t), None) => line.push_str(&format!("\x1b[38;2;{};{};{}m▀{RESET}", t.0, t.1, t.2)),
                (None, Some(b)) => line.push_str(&format!("\x1b[38;2;{};{};{}m▄{RESET}", b.0, b.1, b.2)),
                (Some(t), Some(b)) if t == b => line.push_str(&format!("\x1b[38;2;{};{};{}m█{RESET}", t.0, t.1, t.2)),
                (Some(t), Some(b)) => line.push_str(&format!(
                    "\x1b[38;2;{};{};{};48;2;{};{};{}m▀{RESET}",
                    t.0, t.1, t.2, b.0, b.1, b.2
                )),
            }
        }
        out.push(line);
    }
    out
}

/// A line of the information next to the logo.
pub enum Line {
    Title(String, String),
    Field(&'static str, String),
    /// A field that needs you (shown in signal orange).
    Needs(&'static str, String),
    Blank,
    Hint(String),
}

fn colours() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn render(l: &Line, colour: bool) -> String {
    let (b, d, s, r) = if colour { (BOLD, DIM, SIGNAL, RESET) } else { ("", "", "", "") };
    match l {
        Line::Title(name, rest) => format!("{b}{name}{r}  {d}{rest}{r}"),
        Line::Field(k, v) => format!("{d}{k:<10}{r} {v}"),
        Line::Needs(k, v) => format!("{d}{k:<10}{r} {s}{v}{r}"),
        Line::Blank => String::new(),
        Line::Hint(t) => format!("{d}{t}{r}"),
    }
}

/// Prints the start screen.
pub fn print(lines: &[Line]) {
    let colour = colours();
    let text: Vec<String> = lines.iter().map(|l| render(l, colour)).collect();
    if !colour {
        for t in text {
            println!("{t}");
        }
        return;
    }
    let art = logo();
    let top = art.len().saturating_sub(text.len()) / 2;
    println!();
    for (i, a) in art.iter().enumerate() {
        let t = i.checked_sub(top).and_then(|j| text.get(j)).map(String::as_str).unwrap_or("");
        println!("  {a}   {t}");
    }
    for t in text.iter().skip(art.len().saturating_sub(top)) {
        println!("  {}   {t}", " ".repeat(32));
    }
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_square_and_round() {
        assert!(LOGO.iter().all(|r| r.chars().count() == 32));
        assert_eq!(logo().len(), 16);
        assert!(LOGO[16].contains('W') && LOGO[0].contains('W'), "the path runs through");
    }

    #[test]
    fn plain_text_has_no_escapes() {
        let t = render(&Line::Needs("mandates", "2 waiting".into()), false);
        assert!(!t.contains('\x1b'));
    }
}
