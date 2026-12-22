use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

fn es(e: windows::core::Error) -> String {
    e.to_string()
}

/// Erkennt Text in einem BGRA-Pixelpuffer mit der in Windows eingebauten OCR-Engine.
/// Muss in einem Thread mit initialisiertem COM/WinRT laufen (blockiert bis zum Ergebnis).
pub fn recognize(pixels: &[u8], w: i32, h: i32, lang: &str) -> Result<String, String> {
    let engine = if lang.trim().is_empty() {
        OcrEngine::TryCreateFromUserProfileLanguages()
    } else {
        match Language::CreateLanguage(&HSTRING::from(lang.trim())) {
            Ok(l) => OcrEngine::TryCreateFromLanguage(&l),
            Err(_) => OcrEngine::TryCreateFromUserProfileLanguages(),
        }
    }
    .map_err(|_| {
        "Keine OCR-Sprache verfügbar. Installiere ein Sprachpaket (Windows-Einstellungen > Zeit & Sprache)."
            .to_string()
    })?;

    let max = OcrEngine::MaxImageDimension().map_err(es)? as i32;
    if w > max || h > max {
        return Err(format!("Bereich zu groß (max. {max}px je Seite)."));
    }

    let bmp = SoftwareBitmap::Create(BitmapPixelFormat::Bgra8, w, h).map_err(es)?;
    let writer = DataWriter::new().map_err(es)?;
    writer.WriteBytes(pixels).map_err(es)?;
    let buffer = writer.DetachBuffer().map_err(es)?;
    bmp.CopyFromBuffer(&buffer).map_err(es)?;

    let result = engine.RecognizeAsync(&bmp).map_err(es)?.get().map_err(es)?;
    let lines = result.Lines().map_err(es)?;
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        out.push(line.Text().map_err(es)?.to_string_lossy());
    }
    Ok(out.join("\n").trim().to_string())
}
