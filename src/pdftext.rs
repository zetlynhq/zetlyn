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
    let first = extract_once(bytes.clone())?;
    // Text drawn with the operators ' and " (next line, then show) is dropped by the library: such
    // a PDF read as a scan (use cases, 2026-12-25). Written as Td + Tj, it is read again.
    if matches!(first, Text::None) {
        if let Some(fixed) = with_plain_text_operators(&bytes) {
            if let Ok(t @ Text::Some(_)) = extract_once(fixed) {
                return Ok(t);
            }
        }
    }
    Ok(first)
}

/// The PDF with every ' and " text operator written as the plain operators the library reads
/// (TL leading kept track of: ' is T* then Tj, T* is 0 -leading Td); `None` if it has none.
fn with_plain_text_operators(bytes: &[u8]) -> Option<Vec<u8>> {
    use lopdf::{Object, content::{Content, Operation}};
    let mut doc = lopdf::Document::load_mem(bytes).ok()?;
    let mut changed = false;
    for (_, page) in doc.get_pages() {
        let data = doc.get_page_content(page).ok()?;
        let content = Content::decode(&data).ok()?;
        let mut leading = 0.0f32;
        let mut ops = Vec::with_capacity(content.operations.len());
        let num = |o: &Object| o.as_float().ok().or_else(|| o.as_i64().ok().map(|i| i as f32)).unwrap_or(0.0);
        for op in content.operations {
            let next_line = |leading: f32| Operation::new("Td", vec![Object::Real(0.0), Object::Real(-leading)]);
            match op.operator.as_str() {
                "TL" => {
                    leading = op.operands.first().map(num).unwrap_or(0.0);
                    ops.push(op);
                }
                "T*" => {
                    ops.push(next_line(leading));
                    changed = true;
                }
                "'" => {
                    ops.push(next_line(leading));
                    ops.push(Operation::new("Tj", op.operands));
                    changed = true;
                }
                "\"" if op.operands.len() == 3 => {
                    let mut o = op.operands;
                    let text = o.pop()?;
                    let ac = o.pop()?;
                    let aw = o.pop()?;
                    ops.push(Operation::new("Tw", vec![aw]));
                    ops.push(Operation::new("Tc", vec![ac]));
                    ops.push(next_line(leading));
                    ops.push(Operation::new("Tj", vec![text]));
                    changed = true;
                }
                _ => ops.push(op),
            }
        }
        let encoded = Content { operations: ops }.encode().ok()?;
        doc.change_page_content(page, encoded).ok()?;
    }
    if !changed {
        return None;
    }
    let mut out = vec![];
    doc.save_to(&mut out).ok()?;
    Some(out)
}

fn extract_once(bytes: Vec<u8>) -> Result<Text, String> {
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

    /// A one-page PDF whose lines are drawn with the ' operator.
    fn quote_pdf(lines: &[&str]) -> Vec<u8> {
        let text = format!("BT /F1 11 Tf 50 780 Td 14 TL {} ET", lines.iter().map(|l| format!("({l}) '")).collect::<Vec<_>>().join(" "));
        let objs = ["<< /Type /Catalog /Pages 2 0 R >>".to_string(), "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into()];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offs = vec![];
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let x = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offs {
            out.extend(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }

    #[test]
    fn text_drawn_with_the_quote_operator_is_read() {
        let pdf = quote_pdf(&["Stadtwerke Musterstadt GmbH", "Rechnung Nr. 101", "Gesamtbetrag: 84,20 EUR", "IBAN: DE02 1203 0000 0000 2020 51"]);
        let Ok(Text::Some(t)) = extract(pdf) else { panic!("read as a scan") };
        assert!(t.contains("Gesamtbetrag: 84,20 EUR") && t.contains("DE02 1203"), "{t}");
        assert!(t.lines().count() >= 4, "each line on its own: {t}");
    }

    #[test]
    fn whitespace_is_squeezed() {
        let Text::Some(t) = clean("Rechnung    Nr.\t4711\n\n\nBetrag   47,60 EUR und noch etwas Text damit es reicht ok") else { panic!() };
        assert_eq!(t, "Rechnung Nr. 4711\nBetrag 47,60 EUR und noch etwas Text damit es reicht ok\n");
    }
}
