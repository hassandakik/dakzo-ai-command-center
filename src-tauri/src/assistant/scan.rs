//! Text in pictures and scanned pages, read by the text recognition that is
//! part of Windows. It runs on this computer, inside the separate document
//! reader, and needs no AI model. The result is marked as recognised, since
//! single letters can be wrong. Elsewhere there is no such recognition.
use super::R;
use std::time::Duration;

/// Reading ends before the document reader's own time limit.
const TIME: Duration = Duration::from_secs(22);
#[cfg(windows)]
const PAGES: u32 = 40;

pub(super) fn is_picture(name: &str) -> bool { name.rsplit_once('.').is_some_and(|(_, e)| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff")) }
/// Whether this computer can recognise text at all, without trying it.
pub(super) fn possible() -> bool { cfg!(windows) || cfg!(test) }

#[cfg(windows)]
mod here {
    use super::{Duration, PAGES};
    use std::time::Instant;
    use windows::{core::{Interface, Result}, Data::Pdf::{PdfDocument, PdfPageRenderOptions}, Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode}, Media::Ocr::OcrEngine, Storage::Streams::{DataWriter, IRandomAccessStream, InMemoryRandomAccessStream}};

    pub(super) fn engine() -> Result<OcrEngine> { OcrEngine::TryCreateFromUserProfileLanguages() }
    fn stream(bytes: &[u8]) -> Result<IRandomAccessStream> {
        let s = InMemoryRandomAccessStream::new()?;
        let w = DataWriter::CreateDataWriter(&s)?;
        w.WriteBytes(bytes)?;
        w.StoreAsync()?.join()?;
        w.DetachStream()?;
        s.Seek(0)?;
        s.cast()
    }
    fn lines(engine: &OcrEngine, from: &IRandomAccessStream) -> Result<String> {
        let decoder = BitmapDecoder::CreateAsync(from)?.join()?;
        let (w, h, max) = (decoder.PixelWidth()?, decoder.PixelHeight()?, OcrEngine::MaxImageDimension()?.min(4000));
        let t = BitmapTransform::new()?;
        if w.max(h) > max {
            let small = |v: u32| (u64::from(v) * u64::from(max) / u64::from(w.max(h))).max(1) as u32;
            t.SetScaledWidth(small(w))?;
            t.SetScaledHeight(small(h))?;
            t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        }
        let picture = decoder.GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?;
        let mut out = String::new();
        for line in engine.RecognizeAsync(&picture)?.join()?.Lines()? { out.push_str(&line.Text()?.to_string()); out.push('\n') }
        Ok(out)
    }
    pub(super) fn picture(bytes: &[u8]) -> Result<String> { lines(&engine()?, &stream(bytes)?) }
    pub(super) fn pages(bytes: &[u8], within: Duration) -> Result<String> {
        let (start, engine) = (Instant::now(), engine()?);
        let document = PdfDocument::LoadFromStreamAsync(&stream(bytes)?)?.join()?;
        let (count, mut out, mut read) = (document.PageCount()?, String::new(), 0);
        while read < count.min(PAGES) && start.elapsed() < within {
            let (page, to, how) = (document.GetPage(read)?, InMemoryRandomAccessStream::new()?, PdfPageRenderOptions::new()?);
            // Large enough for small print, whatever size the page claims to have.
            let size = page.Size()?;
            if size.Width >= size.Height { how.SetDestinationWidth(2400)? } else { how.SetDestinationHeight(2400)? }
            page.RenderWithOptionsToStreamAsync(&to, &how)?.join()?;
            to.Seek(0)?;
            out.push_str(&lines(&engine, &to.cast()?)?);
            out.push('\n');
            read += 1;
        }
        if !out.trim().is_empty() && read < count { out.push_str(&format!("[Only the first {read} of {count} pages were read.]\n")) }
        Ok(out)
    }
}
/// Without Windows, tests hide the words of a picture behind this mark.
#[cfg(all(test, not(windows)))]
pub(super) const MARK: &[u8] = b"dakzo-test-words:";

fn recognised(text: Option<String>) -> R<String> {
    let text = text.unwrap_or_default();
    if text.trim().is_empty() { Err("DOCUMENT_HAS_NO_TEXT") } else { Ok(format!("[Text recognised in a picture or scan; single letters may be wrong.]\n{}", text.trim())) }
}
pub(super) fn picture(bytes: &[u8]) -> R<String> {
    #[cfg(windows)]
    let text = here::picture(bytes).ok();
    #[cfg(all(test, not(windows)))]
    let text = bytes.windows(MARK.len()).position(|w| w == MARK).map(|i| String::from_utf8_lossy(&bytes[i + MARK.len()..]).into_owned());
    #[cfg(not(any(windows, test)))]
    let text = { let _ = bytes; None };
    recognised(text)
}
/// The pages of a document that holds pictures instead of text.
pub(super) fn pages(bytes: &[u8]) -> R<String> {
    #[cfg(windows)]
    return recognised(here::pages(bytes, TIME).ok());
    #[cfg(not(windows))]
    { let _ = TIME; picture(bytes) }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    /// The languages Windows can recognise here, for the report of the Windows test.
    #[cfg(windows)]
    pub(crate) fn state() -> &'static str { if here::engine().is_ok() { "ready" } else { "not installed" } }
    #[cfg(not(windows))]
    pub(crate) fn state() -> &'static str { "only on Windows" }
    #[test]
    #[cfg(windows)]
    fn windows_reads_a_picture_and_a_scanned_page() {
        // The report names this state, so a computer without recognition is not taken for a success.
        if here::engine().is_err() { eprintln!("text recognition is not installed"); return }
        for text in [picture(include_bytes!("../../fixtures/scan/text.png")), super::super::documents::here("page.pdf", include_bytes!("../../fixtures/scan/page.pdf").to_vec())] {
            let text = text.unwrap();
            assert!(text.contains("4711") && text.contains("Sam") && text.contains("25"), "{text}");
        }
    }
    #[test]
    fn what_cannot_be_read_is_never_presented_as_text() {
        assert_eq!((picture(b"no picture"), pages(b"%PDF-1.4 broken")), (Err("DOCUMENT_HAS_NO_TEXT"), Err("DOCUMENT_HAS_NO_TEXT")));
        assert!(is_picture("a.PNG") && !is_picture("a.svg") && !is_picture("png"));
        assert_eq!(super::super::documents::here("page.pdf", include_bytes!("../../fixtures/scan/page.pdf").to_vec()).is_ok(), state() == "ready");
    }
}
