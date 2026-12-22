//! Text recognition for scans and photos, on this computer, in Rust only (no system library): PaddleOCR's
//! PP-OCRv5 models (text lines found by the detection model, read by the Latin recognition model:
//! German with ä, ö, ü, ß and €, and 31 other Latin-script languages) on the Rust runtime RTen.
//! The models (about 13 MB) are downloaded only on your request (Settings), checked by their hash.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use image::{RgbImage, imageops::FilterType};
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use serde_json::{Value, json};

/// The model files: name, where from, SHA-256.
const FILES: [(&str, &str, &str); 3] = [
    ("det.onnx", "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det_onnx/resolve/main/inference.onnx", "a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d"),
    ("latin_rec.onnx", "https://huggingface.co/monkt/paddleocr-onnx/resolve/main/languages/latin/rec.onnx", "614ffc2d6d3902d360fad7f1b0dd455ee45e877069d14c4e51a99dc4ef144409"),
    ("latin_dict.txt", "https://huggingface.co/monkt/paddleocr-onnx/resolve/main/languages/latin/dict.txt", "3c0a8a79b612653c25f765271714f71281e4e955962c153e272b7b8c1d2b13ff"),
];
/// About the bytes of the three files.
pub const BYTES: u64 = 12_700_000;

pub static DIR: OnceLock<PathBuf> = OnceLock::new();
static STATE: Mutex<String> = Mutex::new(String::new());
static MODELS: OnceLock<Mutex<Option<std::sync::Arc<Models>>>> = OnceLock::new();

struct Models {
    det: Model,
    rec: Model,
    dict: Vec<String>,
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("models")).join("ocr")
}

/// Whether the three files are there, each with its hash.
pub fn downloaded() -> bool {
    FILES.iter().all(|(name, _, sha)| std::fs::read(dir().join(name)).is_ok_and(|b| hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&b)) == *sha))
}

/// What text recognition can do now, for Settings.
pub fn status() -> Value {
    let st = STATE.lock().unwrap().clone();
    let state = if st.is_empty() { if downloaded() { "downloaded".to_string() } else { "missing".to_string() } } else { st };
    json!({ "state": state, "bytes_total": BYTES, "folder": dir(), "models": "PaddleOCR PP-OCRv5 (detection, Latin recognition)" })
}

/// Downloads the models (only on your request), each checked by its hash before it is kept.
pub async fn download() -> Result<(), String> {
    {
        let mut st = STATE.lock().unwrap();
        if st.as_str() == "downloading" {
            return Err("the download is already running".into());
        }
        *st = "downloading".into();
    }
    let r = async {
        std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(600)).build().map_err(|e| e.to_string())?;
        for (name, url, sha) in FILES {
            let path = dir().join(name);
            if std::fs::read(&path).is_ok_and(|b| hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&b)) == sha) {
                continue;
            }
            let bytes = client.get(url).send().await.map_err(|e| format!("{name}: {e}"))?.bytes().await.map_err(|e| format!("{name}: {e}"))?;
            if hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&bytes)) != sha {
                return Err(format!("{name} does not have the expected content: not kept"));
            }
            std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        }
        Ok::<(), String>(())
    }
    .await;
    *STATE.lock().unwrap() = match &r {
        Ok(()) => "downloaded".into(),
        Err(e) => format!("failed: {e}"),
    };
    r
}

fn models() -> Result<std::sync::Arc<Models>, String> {
    let cell = MODELS.get_or_init(|| Mutex::new(None));
    let mut g = cell.lock().unwrap();
    if let Some(m) = g.as_ref() {
        return Ok(m.clone());
    }
    if !downloaded() {
        return Err("text recognition is not downloaded yet: Settings → Models → Text recognition".into());
    }
    let det = Model::load_file(dir().join("det.onnx")).map_err(|e| e.to_string())?;
    let rec = Model::load_file(dir().join("latin_rec.onnx")).map_err(|e| e.to_string())?;
    let dict = std::fs::read_to_string(dir().join("latin_dict.txt")).map_err(|e| e.to_string())?.lines().map(String::from).collect();
    let m = std::sync::Arc::new(Models { det, rec, dict });
    *g = Some(m.clone());
    Ok(m)
}

/// The text of an image (PNG, JPEG, TIFF, WebP). Blocking.
pub fn image_text(bytes: &[u8]) -> Result<String, String> {
    let m = models()?;
    let img = image::load_from_memory(bytes).map_err(|e| format!("the image could not be read: {e}"))?.into_rgb8();
    Ok(read(&m, &img).join("\n"))
}

/// The text of a scanned PDF: the images on its pages, read one after the other. Blocking.
pub fn pdf_text(bytes: &[u8]) -> Result<String, String> {
    let m = models()?;
    let doc = lopdf::Document::load_mem(bytes).map_err(|e| format!("the PDF could not be read: {e}"))?;
    let mut pages = vec![];
    for (_, page) in doc.get_pages().into_iter().take(30) {
        for im in doc.get_page_images(page).unwrap_or_default() {
            let Some(img) = pdf_image(&doc, &im) else { continue };
            // Small pictures (logos) are no pages.
            if img.width() < 300 || img.height() < 100 {
                continue;
            }
            pages.push(read(&m, &img).join("\n"));
        }
    }
    if pages.is_empty() {
        return Err("no page image this reader understands (e.g. black-and-white fax compression)".into());
    }
    Ok(pages.join("\n\n"))
}

/// A page image of a PDF: JPEG as it is, uncompressed or Flate pixels in RGB or grey, 8 bits.
fn pdf_image(doc: &lopdf::Document, im: &lopdf::xobject::PdfImage) -> Option<RgbImage> {
    let filters = im.filters.clone().unwrap_or_default();
    if filters.iter().any(|f| f == "DCTDecode") {
        return image::load_from_memory(im.content).ok().map(|i| i.into_rgb8());
    }
    if filters.iter().any(|f| f != "FlateDecode") || im.bits_per_component != Some(8) {
        return None;
    }
    let raw = doc.get_object(im.id).ok()?.as_stream().ok()?.decompressed_content().ok()?;
    let (w, h) = (im.width as u32, im.height as u32);
    match im.color_space.as_deref() {
        Some("DeviceRGB") => RgbImage::from_raw(w, h, raw),
        Some("DeviceGray") => image::GrayImage::from_raw(w, h, raw).map(|g| image::DynamicImage::ImageLuma8(g).into_rgb8()),
        _ => None,
    }
}

/// The lines of text in an image, top to bottom.
fn read(m: &Models, img: &RgbImage) -> Vec<String> {
    let (w, h) = img.dimensions();
    if w < 8 || h < 8 {
        return vec![];
    }
    // Detection on the image scaled to 1600 on its longest side (small text grows), sides in 32s.
    let scale = 1600.0 / w.max(h) as f32;
    let (dw, dh) = (((w as f32 * scale / 32.0).round().max(1.0) * 32.0) as u32, ((h as f32 * scale / 32.0).round().max(1.0) * 32.0) as u32);
    let small = image::imageops::resize(img, dw, dh, FilterType::Triangle);
    let (mean, std) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
    let mut x = NdTensor::<f32, 4>::zeros([1, 3, dh as usize, dw as usize]);
    for (px, py, p) in small.enumerate_pixels() {
        for c in 0..3 {
            x[[0, c, py as usize, px as usize]] = (p[c] as f32 / 255.0 - mean[c]) / std[c];
        }
    }
    let Ok(out) = m.det.run_one(x.view().into(), None).map_err(|e| e.to_string()).and_then(|v| NdTensor::<f32, 4>::try_from(v).map_err(|e| e.to_string())) else { return vec![] };
    let (mh, mw) = (out.size(2), out.size(3));
    // Text regions: connected points above the threshold, as rectangles grown back to the text.
    let on = |y: usize, x: usize| out[[0, 0, y, x]] > 0.3;
    let mut seen = vec![false; mh * mw];
    let mut boxes = vec![];
    for y0 in 0..mh {
        for x0 in 0..mw {
            if seen[y0 * mw + x0] || !on(y0, x0) {
                continue;
            }
            let (mut x1, mut y1, mut x2, mut y2, mut n, mut score) = (x0, y0, x0, y0, 0usize, 0f32);
            let mut stack = vec![(y0, x0)];
            seen[y0 * mw + x0] = true;
            while let Some((yy, xx)) = stack.pop() {
                n += 1;
                score += out[[0, 0, yy, xx]];
                (x1, x2, y1, y2) = (x1.min(xx), x2.max(xx), y1.min(yy), y2.max(yy));
                for (dy, dx) in [(0i64, 1i64), (1, 0), (0, -1), (-1, 0)] {
                    let (ny, nx) = (yy as i64 + dy, xx as i64 + dx);
                    if ny >= 0 && nx >= 0 && (ny as usize) < mh && (nx as usize) < mw && !seen[ny as usize * mw + nx as usize] && on(ny as usize, nx as usize) {
                        seen[ny as usize * mw + nx as usize] = true;
                        stack.push((ny as usize, nx as usize));
                    }
                }
            }
            if n < 10 || score / (n as f32) < 0.6 || y2 - y1 < 3 {
                continue;
            }
            let (bw, bh) = ((x2 - x1 + 1) as f32, (y2 - y1 + 1) as f32);
            let d = (bw * bh * 1.5) / (2.0 * (bw + bh));
            let (sx, sy) = (w as f32 / mw as f32, h as f32 / mh as f32);
            let bx1 = ((x1 as f32 - d) * sx).max(0.0) as u32;
            let by1 = ((y1 as f32 - d) * sy).max(0.0) as u32;
            let bx2 = (((x2 as f32 + 1.0 + d) * sx) as u32).min(w);
            let by2 = (((y2 as f32 + 1.0 + d) * sy) as u32).min(h);
            if bx2 > bx1 + 2 && by2 > by1 + 2 {
                boxes.push((bx1, by1, bx2, by2));
            }
        }
    }
    boxes.sort_by_key(|b| (b.1 / 20, b.0));
    let mut lines: Vec<(u32, u32, String)> = vec![];
    for (bx1, by1, bx2, by2) in boxes {
        let text = recognise(m, &image::imageops::crop_imm(img, bx1, by1, bx2 - bx1, by2 - by1).to_image());
        if text.is_empty() {
            continue;
        }
        // Pieces whose middle lies within the line's height join that line.
        let mid = (by1 + by2) / 2;
        match lines.last_mut() {
            Some((top, bottom, l)) if mid > *top && mid < *bottom => {
                l.push(' ');
                l.push_str(&text);
            }
            _ => lines.push((by1, by2, text)),
        }
    }
    lines.into_iter().map(|(_, _, l)| l).collect()
}

/// One line of text: the recognition model's best character per step, repeats and blanks dropped.
fn recognise(m: &Models, line: &RgbImage) -> String {
    let rw = ((48.0 * line.width() as f32 / line.height() as f32).ceil() as u32).clamp(8, 3200);
    let line = image::imageops::resize(line, rw, 48, FilterType::Triangle);
    let mut x = NdTensor::<f32, 4>::zeros([1, 3, 48, rw as usize]);
    for (px, py, p) in line.enumerate_pixels() {
        for c in 0..3 {
            x[[0, c, py as usize, px as usize]] = (p[c] as f32 / 255.0 - 0.5) / 0.5;
        }
    }
    let Ok(probs) = m.rec.run_one(x.view().into(), None).map_err(|e| e.to_string()).and_then(|v| NdTensor::<f32, 3>::try_from(v).map_err(|e| e.to_string())) else { return String::new() };
    let (steps, classes) = (probs.size(1), probs.size(2));
    let mut text = String::new();
    let mut last = 0usize;
    for t in 0..steps {
        let mut best = 0usize;
        for k in 1..classes {
            if probs[[0, t, k]] > probs[[0, t, best]] {
                best = k;
            }
        }
        if best != 0 && best != last {
            text.push_str(m.dict.get(best - 1).map(String::as_str).unwrap_or(" "));
        }
        last = best;
    }
    text.trim().to_string()
}
