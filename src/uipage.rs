//! The page from its parts (2026-12-30): `ui/index.html` names its style and scripts on lines of
//! their own, `<!--include style.css-->`, each replaced by that file. Zetlyn is built with the page
//! assembled (`build.rs`); with `ZETLYN_UI_DIR` set it assembles it from that folder on every
//! request instead, so a change to the page shows without building Zetlyn again (for working on
//! the page, in a test instance).

/// The page: `index.html` in `dir`, each include line replaced by its file (a plain path inside
/// `dir`; the file's last line break is the line's own).
pub fn assemble(dir: &std::path::Path) -> Result<String, String> {
    let read = |p: &str| std::fs::read_to_string(dir.join(p)).map_err(|e| format!("ui/{p}: {e}"));
    let main = read("index.html")?;
    let mut out = Vec::new();
    for line in main.split('\n') {
        // A checkout with Windows line ends has a \r before each line break.
        match line.trim_end_matches('\r').strip_prefix("<!--include ").and_then(|r| r.strip_suffix("-->")) {
            Some(f) => {
                if f.is_empty() || f.starts_with('/') || f.contains("..") || f.contains('\\') || !f.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) {
                    return Err(format!("ui/index.html includes {f}: only a plain path inside ui/"));
                }
                let text = read(f)?;
                let text = text.strip_suffix('\n').unwrap_or(&text);
                out.push(if line.ends_with('\r') { text.strip_suffix('\r').unwrap_or(text).to_string() + "\r" } else { text.to_string() });
            }
            None => out.push(line.to_string()),
        }
    }
    Ok(out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_assembled_from_its_parts_and_only_from_inside_ui() {
        let page = assemble(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui").as_path()).unwrap();
        assert_eq!(page, crate::web::INDEX, "built in is what ui/ assembles to");
        assert!(!page.contains("<!--include "), "every part is included");
        let dir = std::env::temp_dir().join(format!("zetlyn-uipage-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("js")).unwrap();
        std::fs::write(dir.join("js/a.js"), "let a = 1;\nlet b = 2;\n").unwrap();
        std::fs::write(dir.join("index.html"), "<script>\n<!--include js/a.js-->\n</script>").unwrap();
        assert_eq!(assemble(&dir).unwrap(), "<script>\nlet a = 1;\nlet b = 2;\n</script>");
        std::fs::write(dir.join("index.html"), "<script>\r\n<!--include js/a.js-->\r\n</script>").unwrap();
        assert_eq!(assemble(&dir).unwrap(), "<script>\r\nlet a = 1;\nlet b = 2;\r\n</script>", "Windows line ends");
        for bad in ["../secret", "/etc/passwd", "js/../../x", "js\\a.js"] {
            std::fs::write(dir.join("index.html"), format!("<!--include {bad}-->")).unwrap();
            assert!(assemble(&dir).is_err(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
