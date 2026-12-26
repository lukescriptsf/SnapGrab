//! Laden von Bildern und PDFs (über die in Windows eingebauten WinRT-Decoder).

use windows::core::{Interface, HSTRING};
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat};
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStream, InMemoryRandomAccessStream};
use windows::Storage::StorageFile;
use windows::UI::Color;

fn es(e: windows::core::Error) -> String {
    e.to_string()
}

pub struct Pixels {
    pub px: Vec<u8>,
    pub w: i32,
    pub h: i32,
}

fn decode(stream: &IRandomAccessStream) -> Result<Pixels, String> {
    let dec = BitmapDecoder::CreateAsync(stream).map_err(es)?.get().map_err(es)?;
    let sb = dec
        .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore)
        .map_err(es)?
        .get()
        .map_err(es)?;
    let w = sb.PixelWidth().map_err(es)?;
    let h = sb.PixelHeight().map_err(es)?;
    let n = (w as usize) * (h as usize) * 4;
    let buf = Buffer::Create(n as u32).map_err(es)?;
    sb.CopyToBuffer(&buf).map_err(es)?;
    let reader = DataReader::FromBuffer(&buf).map_err(es)?;
    let mut px = vec![0u8; n];
    reader.ReadBytes(&mut px).map_err(es)?;
    for c in px.chunks_exact_mut(4) {
        c[3] = 255;
    }
    Ok(Pixels { px, w, h })
}

pub fn load_image(path: &str) -> Result<Pixels, String> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))
        .map_err(es)?
        .get()
        .map_err(es)?;
    let stream = file.OpenReadAsync().map_err(es)?.get().map_err(es)?;
    let stream: IRandomAccessStream = stream.cast().map_err(es)?;
    decode(&stream)
}

pub struct Pdf {
    doc: PdfDocument,
}

impl Pdf {
    pub fn open(path: &str) -> Result<Pdf, String> {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))
            .map_err(es)?
            .get()
            .map_err(es)?;
        let doc = PdfDocument::LoadFromFileAsync(&file).map_err(es)?.get().map_err(es)?;
        Ok(Pdf { doc })
    }

    pub fn pages(&self) -> usize {
        self.doc.PageCount().unwrap_or(0) as usize
    }

    pub fn render(&self, index: usize) -> Result<Pixels, String> {
        let page = self.doc.GetPage(index as u32).map_err(es)?;
        let size = page.Size().map_err(es)?;
        let opts = PdfPageRenderOptions::new().map_err(es)?;
        let width = ((size.Width * 2.0) as u32).clamp(600, 3000);
        opts.SetDestinationWidth(width).map_err(es)?;
        opts.SetBackgroundColor(Color { A: 255, R: 255, G: 255, B: 255 }).map_err(es)?;
        let stream = InMemoryRandomAccessStream::new().map_err(es)?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)
            .map_err(es)?
            .get()
            .map_err(es)?;
        stream.Seek(0).map_err(es)?;
        let stream: IRandomAccessStream = stream.cast().map_err(es)?;
        decode(&stream)
    }
}
