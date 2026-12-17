use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use anyhow::{Error, Context, format_err};
use super::{Framebuffer, UpdateMode};
use crate::color::{Color, WHITE};
use crate::geom::{Point, Rectangle, lerp};

#[derive(Debug, Clone)]
pub struct Pixmap {
    pub width: u32,
    pub height: u32,
    pub samples: usize,
    pub data: Vec<u8>,
}

impl Pixmap {
    pub fn new(width: u32, height: u32, samples: usize) -> Pixmap {
        let len = samples * (width * height) as usize;
        Pixmap {
            width,
            height,
            samples,
            data: vec![WHITE.gray(); len],
        }
    }

    pub fn try_new(width: u32, height: u32, samples: usize) -> Option<Pixmap> {
        let mut data = Vec::new();
        let len = samples * (width * height) as usize;
        data.try_reserve_exact(len).ok()?;
        data.resize(len, WHITE.gray());
        Some(Pixmap {
            width,
            height,
            samples,
            data,
        })
    }

    pub fn empty(width: u32, height: u32, samples: usize) -> Pixmap {
        Pixmap {
            width,
            height,
            samples,
            data: Vec::new(),
        }
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn from_png<P: AsRef<Path>>(path: P) -> Result<Pixmap, Error> {
        let file = File::open(path.as_ref())?;
        let decoder = png::Decoder::new(BufReader::new(file));
        let mut reader = decoder.read_info()?;
        let info = reader.info();
        let mut pixmap = Pixmap::new(info.width, info.height, info.color_type.samples());
        reader.next_frame(pixmap.data_mut())?;
        Ok(pixmap)
    }

    #[inline]
    pub fn get_pixel(&self, x: u32, y: u32) -> Color {
        if self.data.is_empty() {
            return WHITE;
        }
        let addr = self.samples * (y * self.width + x) as usize;
        if self.samples == 1 {
            Color::Gray(self.data[addr])
        } else {
            Color::from_rgb(&self.data[addr..addr+3])
        }
    }
}

impl Framebuffer for Pixmap {
    fn draw_framed_pixmap(&mut self, image: &Pixmap, rect: &Rectangle, pt: Point) {
        let dest = rect![pt, pt + pt!(rect.width() as i32,rect.height() as i32)];
        if image.samples != self.samples || !matches!(self.samples,1|3)
            || image.data.is_empty() || self.data.is_empty()
            || !self.rect().contains(&dest) || !image.rect().contains(rect) {
            return self.draw_framed_pixmap_pixels(image,rect,pt);
        }
        let bytes = rect.width() as usize * self.samples;
        for y in 0..rect.height() as usize {
            let from = ((rect.min.y as usize+y)*image.width as usize + rect.min.x as usize)*self.samples;
            let to = ((pt.y as usize+y)*self.width as usize + pt.x as usize)*self.samples;
            self.data[to..to+bytes].copy_from_slice(&image.data[from..from+bytes]);
        }
    }

    fn draw_mask(&mut self, origin: Point, width: usize, data: &[u8], color: Color) {
        let stride = self.width as usize;
        if self.samples != 1 || self.data.is_empty() || origin.x < 0 || origin.y < 0
            || origin.x as usize + width > stride || origin.y as usize + data.len()/width > self.height as usize {
            return self.draw_mask_pixels(origin, width, data, color);
        }
        let gray = color.gray() as f32;
        let start = origin.y as usize * stride + origin.x as usize;
        for (dy,mask) in data.chunks_exact(width).enumerate() {
            let offset = start + dy * stride;
            let row = &mut self.data[offset..offset+width];
            for (pixel,&a) in row.iter_mut().zip(mask) {
                *pixel = lerp(*pixel as f32, gray, a as f32 / 255.) as u8;
            }
        }
    }

    fn draw_rectangle(&mut self, rect: &Rectangle, color: Color) {
        if self.samples != 1 || !self.rect().contains(rect) || rect.min.x >= rect.max.x {
            return self.draw_rectangle_pixels(rect,color);
        }
        if self.data.is_empty() { return; }
        let gray = color.gray();
        for y in rect.min.y..rect.max.y {
            let base = y as usize * self.width as usize;
            self.data[base+rect.min.x as usize..base+rect.max.x as usize].fill(gray);
        }
    }

    fn set_pixel(&mut self, x: u32, y: u32, color: Color) {
        if x >= self.width || y >= self.height {
            return;
        }
        if self.data.is_empty() {
            return;
        }
        let addr = self.samples * (y * self.width + x) as usize;
        if self.samples == 1 {
            self.data[addr] = color.gray();
        } else {
            let rgb = color.rgb();
            self.data[addr..addr+3].copy_from_slice(&rgb);
        }
    }

    fn set_blended_pixel(&mut self, x: u32, y: u32, color: Color, alpha: f32) {
        if alpha >= 1.0 {
            self.set_pixel(x, y, color);
            return;
        }
        if x >= self.width || y >= self.height {
            return;
        }
        if self.data.is_empty() {
            return;
        }
        let addr = self.samples * (y * self.width + x) as usize;
        if self.samples == 1 {
            self.data[addr] = lerp(self.data[addr] as f32, color.gray() as f32, alpha) as u8;
        } else {
            let rgb = color.rgb();
            for (i, c) in self.data[addr..addr+3].iter_mut().enumerate() {
                *c = lerp(*c as f32, rgb[i] as f32, alpha) as u8;
            }
        }
    }

    fn invert_region(&mut self, rect: &Rectangle) {
        if self.data.is_empty() {
            return;
        }
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let addr = self.samples * (y * self.width as i32 + x) as usize;
                if self.samples == 1 {
                    self.data[addr] = 255 - self.data[addr];
                } else {
                    for c in self.data[addr..addr+3].iter_mut() {
                        *c = 255 - *c;
                    }
                }
            }
        }
    }

    fn shift_region(&mut self, rect: &Rectangle, drift: u8) {
        if self.data.is_empty() {
            return;
        }
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let addr = self.samples * (y * self.width as i32 + x) as usize;
                if self.samples == 1 {
                    self.data[addr] = self.data[addr].saturating_sub(drift);
                } else {
                    for c in self.data[addr..addr+3].iter_mut() {
                        *c = c.saturating_sub(drift);
                    }
                }
            }
        }
    }

    fn update(&mut self, _rect: &Rectangle, _mode: UpdateMode) -> Result<u32, Error> {
        Ok(1)
    }

    fn wait(&self, _: u32) -> Result<i32, Error> {
        Ok(1)
    }

    fn save(&self, path: &str) -> Result<(), Error> {
        if self.data.is_empty() {
            return Err(format_err!("nothing to save"));
        }
        let (width, height) = self.dims();
        let file = File::create(path).with_context(|| format!("can't create output file {}", path))?;
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_color(if self.samples == 3 { png::ColorType::Rgb } else { png::ColorType::Grayscale });
        let mut writer = encoder.write_header().with_context(|| format!("can't write PNG header for {}", path))?;
        writer.write_image_data(&self.data).with_context(|| format!("can't write PNG data to {}", path))?;
        Ok(())
    }

    fn set_rotation(&mut self, _n: i8) -> Result<(u32, u32), Error> {
        Err(format_err!("unsupported"))
    }

    fn set_monochrome(&mut self, _enable: bool) {
    }

    fn set_dithered(&mut self, _enable: bool) {
    }

    fn set_inverted(&mut self, _enable: bool) {
    }

    fn monochrome(&self) -> bool {
        false
    }

    fn dithered(&self) -> bool {
        false
    }

    fn inverted(&self) -> bool {
        false
    }

    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }
}

#[cfg(test)]
mod fast_path_tests {
    use super::*;
    use crate::color::BLACK;

    #[test]
    fn mask_blending_matches_pixel_path() {
        let coverage: Vec<_> = (0..=255).cycle().take(65536).collect();
        for ink in [BLACK, WHITE, Color::Gray(71), Color::Rgb(10,40,202)] {
            for at in [Point::new(0,0), Point::new(-12,3), Point::new(211,229)] {
                let mut page = Pixmap::new(256,256,1);
                for (n,pixel) in page.data.iter_mut().enumerate() { *pixel = (n/256) as u8; }
                let mut reference = page.clone();
                page.draw_mask(at,256,&coverage,ink);
                reference.draw_mask_pixels(at,256,&coverage,ink);
                assert_eq!(page.data,reference.data);
            }
        }
    }

    #[test]
    fn cropped_image_and_fill_match_pixel_path() {
        for samples in [1,3] {
            let mut image = Pixmap::new(31,41,samples);
            for (i,v) in image.data.iter_mut().enumerate() { *v = i as u8; }
            let mut page = Pixmap::new(29,35,samples);
            let mut reference = page.clone();
            let bounds = rect![2,5,26,30];
            page.draw_rectangle(&bounds,BLACK);
            reference.draw_rectangle_pixels(&bounds,BLACK);
            page.draw_framed_pixmap(&image,&bounds,pt!(3,1));
            reference.draw_framed_pixmap_pixels(&image,&bounds,pt!(3,1));
            assert_eq!(page.data,reference.data);
            page.draw_pixmap(&image,pt!(-4,-7));
            reference.draw_framed_pixmap_pixels(&image,&rect![4,7,31,41],pt!(0,0));
            assert_eq!(page.data,reference.data);
        }
    }
}
