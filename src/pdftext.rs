//! The text of a PDF, with a Rust library (no OCR). A PDF without a text layer (usually a scan)
//! gives no text; Zetlyn then says so instead of guessing.

use std::{panic, time::Duration};

/// Below this many letters a PDF counts as having no text (a scan, an image).
const MIN_LETTERS: usize = 40;
/// At most this much text is kept per document.
const MAX_CHARS: usize = 60_000;

#[derive(Debug)]
pub enum Text {
    Some(String),
    /// No text layer: probably a scan.
    None,
}

/// Extracts the text. Blocking; the library can be slow or panic on odd files, so it runs on its
/// own thread with a time limit.
pub fn extract(bytes: Vec<u8>) -> Result<Text, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&bytes));
        let _ = tx.send(r);
    });
    let raw = match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Ok(Ok(t))) => t,
        Ok(Ok(Err(e))) => return Err(format!("the PDF could not be read: {e}")),
        Ok(Err(_)) => return Err("the PDF could not be read (the reader failed on it)".into()),
        Err(_) => return Err("reading the PDF took longer than 30 s".into()),
    };
    Ok(clean(&raw))
}

fn clean(raw: &str) -> Text {
    let mut out = String::with_capacity(raw.len().min(MAX_CHARS));
    for line in raw.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            continue;
        }
        if out.len() + line.len() + 1 > MAX_CHARS {
            break;
        }
        out.push_str(&line);
        out.push('\n');
    }
    if out.chars().filter(|c| c.is_alphabetic()).count() < MIN_LETTERS { Text::None } else { Text::Some(out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_or_tiny_text_counts_as_none() {
        assert!(matches!(clean("  \n 12 \n"), Text::None));
        assert!(matches!(clean(&"Rechnung Nummer 4711 ".repeat(5)), Text::Some(_)));
    }

    #[test]
    fn whitespace_is_squeezed() {
        let Text::Some(t) = clean("Rechnung    Nr.\t4711\n\n\nBetrag   47,60 EUR und noch etwas Text damit es reicht ok") else { panic!() };
        assert_eq!(t, "Rechnung Nr. 4711\nBetrag 47,60 EUR und noch etwas Text damit es reicht ok\n");
    }
}
