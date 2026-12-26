//! Bounded image decoding and resizing for local files, encoded bytes, and URLs.
use crate::{Error, Result};
use image::{DynamicImage, ImageReader, imageops::FilterType};
use std::{io::Cursor, io::Read, path::Path};

/// Default maximum encoded image size accepted by [`ImageLoader`].
pub const DEFAULT_MAX_BYTES: usize = 16 * 1024 * 1024;

/// Options applied after decoding an image.
#[derive(Debug, Clone, Copy, Default)]
pub struct ResizeOptions {
    /// Requested width in pixels. Zero leaves the width unconstrained.
    pub width: u32,
    /// Requested height in pixels. Zero leaves the height unconstrained.
    pub height: u32,
    /// Fit the image inside the requested bounds while preserving its aspect ratio.
    pub preserve_ratio: bool,
    /// Use a higher-quality filter when resizing.
    pub smooth: bool,
}

/// Loads supported raster images from memory, disk, or HTTP(S).
///
/// Decoding is synchronous. URL loading is asynchronous and uses the supplied
/// `reqwest` client, allowing callers to share connection settings and pools.
#[derive(Clone)]
pub struct ImageLoader {
    client: reqwest::Client,
    max_bytes: usize,
}

impl ImageLoader {
    /// Creates a loader with the default encoded-image size limit.
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            client,
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }

    /// Sets the maximum number of encoded bytes accepted by file and URL loads.
    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// Decodes image bytes and optionally resizes the result.
    ///
    /// Supported formats are PNG, JPEG, GIF, WebP, and BMP. Animated formats
    /// are decoded as a single representative frame.
    pub fn load_bytes(&self, bytes: &[u8], options: ResizeOptions) -> Result<DynamicImage> {
        self.check_size(bytes.len())?;
        let image = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()?
            .decode()
            .map_err(Error::Image)?;
        Ok(resize(image, options))
    }

    /// Reads and decodes an image file.
    pub fn load_file(&self, path: &Path, options: ResizeOptions) -> Result<DynamicImage> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(self.max_bytes.saturating_add(1) as u64)
            .read_to_end(&mut bytes)?;
        self.load_bytes(&bytes, options)
    }

    /// Fetches and decodes an image over HTTP(S).
    pub async fn load_url(&self, url: &str, options: ResizeOptions) -> Result<DynamicImage> {
        let mut response = self.client.get(url).send().await?.error_for_status()?;
        if response
            .content_length()
            .is_some_and(|length| length > self.max_bytes as u64)
        {
            return Err(Error::ImageTooLarge(self.max_bytes));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if bytes.len().saturating_add(chunk.len()) > self.max_bytes {
                return Err(Error::ImageTooLarge(self.max_bytes));
            }
            bytes.extend_from_slice(&chunk);
        }
        self.load_bytes(&bytes, options)
    }

    fn check_size(&self, size: usize) -> Result<()> {
        if size > self.max_bytes {
            return Err(Error::ImageTooLarge(self.max_bytes));
        }
        Ok(())
    }
}

/// Renders the front face and hat layer from a Java player skin as a pixel-sharp PNG.
pub fn player_face(skin: &DynamicImage) -> Result<Vec<u8>> {
    if skin.width() != 64 || !matches!(skin.height(), 32 | 64) {
        return Err(Error::Invalid("Minecraft skin dimensions"));
    }
    let mut face = skin.crop_imm(8, 8, 8, 8).into_rgba8();
    let hat = skin.crop_imm(40, 8, 8, 8).into_rgba8();
    // Legacy skins often fill the unused hat area with a solid color.
    if skin.height() == 64 || hat.pixels().any(|p| p[3] < 255) {
        image::imageops::overlay(&mut face, &hat, 0, 0);
    }
    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(face)
        .resize_exact(112, 112, FilterType::Nearest)
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(Error::Image)?;
    Ok(png.into_inner())
}

fn resize(image: DynamicImage, options: ResizeOptions) -> DynamicImage {
    let (source_width, source_height) = (image.width(), image.height());
    let width = if options.width == 0 {
        source_width
    } else {
        options.width
    };
    let height = if options.height == 0 {
        source_height
    } else {
        options.height
    };
    if width == source_width && height == source_height {
        return image;
    }
    if options.preserve_ratio {
        image.thumbnail(width, height)
    } else {
        image.resize_exact(
            width,
            height,
            if options.smooth {
                FilterType::Lanczos3
            } else {
                FilterType::Nearest
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    #[test]
    fn player_face_combines_layers_and_rejects_non_skins() -> Result<()> {
        let mut skin = RgbaImage::new(64, 64);
        skin.put_pixel(8, 8, Rgba([1, 2, 3, 255]));
        skin.put_pixel(41, 8, Rgba([4, 5, 6, 255]));
        let png = player_face(&DynamicImage::ImageRgba8(skin))?;
        let face = image::load_from_memory(&png)
            .map_err(Error::Image)?
            .into_rgba8();
        assert_eq!(face.get_pixel(0, 0).0, [1, 2, 3, 255]);
        assert_eq!(face.get_pixel(14, 0).0, [4, 5, 6, 255]);
        assert!(player_face(&DynamicImage::new_rgba8(8, 8)).is_err());
        Ok(())
    }

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            width,
            height,
            Rgba([20, 40, 60, 255]),
        ));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn load_bytes_should_decode_image_at_intrinsic_size() {
        let loader = ImageLoader::new(reqwest::Client::new());
        let decoded = loader
            .load_bytes(&png_bytes(8, 4), ResizeOptions::default())
            .unwrap();
        assert_eq!((decoded.width(), decoded.height()), (8, 4));
    }

    #[test]
    fn load_bytes_should_preserve_ratio_inside_requested_bounds() {
        let loader = ImageLoader::new(reqwest::Client::new());
        let decoded = loader
            .load_bytes(
                &png_bytes(8, 4),
                ResizeOptions {
                    width: 4,
                    height: 3,
                    preserve_ratio: true,
                    smooth: true,
                },
            )
            .unwrap();
        assert_eq!((decoded.width(), decoded.height()), (4, 2));
    }

    #[test]
    fn load_bytes_should_reject_oversized_encoded_data() {
        let loader = ImageLoader::new(reqwest::Client::new()).with_max_bytes(2);
        assert!(matches!(
            loader.load_bytes(&png_bytes(2, 2), ResizeOptions::default()),
            Err(Error::ImageTooLarge(2))
        ));
    }

    #[test]
    fn load_bytes_should_reject_unsupported_or_corrupt_data() {
        let loader = ImageLoader::new(reqwest::Client::new());
        assert!(matches!(
            loader.load_bytes(b"not an image", ResizeOptions::default()),
            Err(Error::Image(_))
        ));
    }
}
