use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use anyhow::{Result, anyhow, Context};
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::ColorType;

use super::tab::TabInfo;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum CoverageStatus {
    None,
    Partial, // 0
    Full,    // 254 (or others)
}

pub struct GeoTiff {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>, // Assumes 8-bit or similar for now.
    pub color_type: ColorType,
    // (origin_lon, pixel_width, origin_lat, pixel_height)
    pub transform: (f64, f64, f64, f64, f64, f64),
}

impl GeoTiff {
    pub fn open<P: AsRef<Path>>(tiff_path: P, tab_path: Option<P>) -> Result<Self> {
        let file = File::open(&tiff_path).with_context(|| format!("Failed to open TIFF at {:?}", tiff_path.as_ref()))?;
        let reader = BufReader::new(file);
        
        // Fix for non-exhaustive Limits struct
        let mut limits = Limits::default();
        limits.decoding_buffer_size = usize::MAX; 
        
        let mut decoder = Decoder::new(reader)?
            .with_limits(limits);
        
        let (width, height) = decoder.dimensions()?;
        let color_type = decoder.colortype()?;
        
        // Read image data
        let decoding_result = decoder.read_image()?;
        
        let data = match decoding_result {
            DecodingResult::U8(v) => v,
            // For simplicity, error on others or map them.
            _ => return Err(anyhow!("Only U8 TIFFs are supported in this version")),
        };

        // Georeferencing
        let transform = if let Some(t_path) = tab_path {
            let info = TabInfo::from_file(t_path)?;
            info.get_affine_transform()?
        } else {
             return Err(anyhow!("TAB file parsing required for now as primary georeference source"));
        };

        Ok(GeoTiff {
            width,
            height,
            data,
            color_type,
            transform,
        })
    }

    pub fn get_pixel(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let channels = match self.color_type {
            ColorType::Gray(8) => 1,
            ColorType::RGB(8) => 3,
            ColorType::RGBA(8) => 4,
            ColorType::CMYK(8) => 4,
            _ => 1, 
        };

        let index = (y as usize * self.width as usize + x as usize) * channels;
        
        if index < self.data.len() {
             Some(self.data[index])
        } else {
            None
        }
    }

    /// Converts Lat/Lon to Pixel coordinates (x, y)
    /// Inverse of:
    /// lon = A*x + B*y + C
    /// lat = D*x + E*y + F
    ///
    /// Solving for x,y:
    /// x = [(lon - C)E - (lat - F)B] / (AE - BD)
    /// y = [(lat - F)A - (lon - C)D] / (AE - BD)
    pub fn lat_lon_to_pixel(&self, lat: f64, lon: f64) -> (i32, i32) {
        let (a, b, c, d, e, f) = self.transform;
        
        let det = a * e - b * d;
        // If det is 0 (singular), we can't inverse. But tab.rs checks for this.
        
        let x = ((lon - c) * e - (lat - f) * b) / det;
        let y = ((lat - f) * a - (lon - c) * d) / det;

        (x.floor() as i32, y.floor() as i32)
    }

    pub fn pixel_to_lat_lon(&self, x: f64, y: f64) -> (f64, f64) {
        let (a, b, c, d, e, f) = self.transform;
        // lon = A*x + B*y + C
        // lat = D*x + E*y + F
        let lon = a * x + b * y + c;
        let lat = d * x + e * y + f;
        (lat, lon)
    }

    pub fn get_bounds(&self) -> (f64, f64, f64, f64) {
        // Transform all 4 corners to find min/max lat/lon in case of rotation
        let (lat1, lon1) = self.pixel_to_lat_lon(0.0, 0.0);
        let (lat2, lon2) = self.pixel_to_lat_lon(self.width as f64, 0.0);
        let (lat3, lon3) = self.pixel_to_lat_lon(0.0, self.height as f64);
        let (lat4, lon4) = self.pixel_to_lat_lon(self.width as f64, self.height as f64);
        
        let min_lat = lat1.min(lat2).min(lat3).min(lat4);
        let max_lat = lat1.max(lat2).max(lat3).max(lat4);
        let min_lon = lon1.min(lon2).min(lon3).min(lon4);
        let max_lon = lon1.max(lon2).max(lon3).max(lon4);
        
        (min_lat, min_lon, max_lat, max_lon)
    }

    pub fn check_window_coverage(&self, lat: f64, lon: f64, window_size: i32) -> CoverageStatus {
        let (px, py) = self.lat_lon_to_pixel(lat, lon);
        let half_win = window_size / 2;

        let mut full_pixels = 0; // 254
        let mut partial_pixels = 0; // 0
        // Total pixels in window could be checked against threshold if needed.

        for dy in -half_win..=half_win {
            for dx in -half_win..=half_win {
                let x = px + dx;
                let y = py + dy;

                if x >= 0 && x < self.width as i32 && y >= 0 && y < self.height as i32 {
                     if let Some(val) = self.get_pixel(x as u32, y as u32) {
                         // 255 = Background (Ignore)
                         // 254 = Full Coverage
                         // 0   = Partial Coverage
                         match val {
                             255 => {}, // Background
                             0 => partial_pixels += 1, // Explicit Partial
                             254 => full_pixels += 1, // Explicit Full
                             _ => {}, // Ignore all other values (Anti-aliasing / Noise) 
                         }
                     }
                }
            }
        }
        
        if full_pixels == 0 && partial_pixels == 0 {
             return CoverageStatus::None;
        }

        // Logic: specific rule? 
        // User asked: "0 - cobertura parcial / 1 cobertural plena"
        // Let's assume if there are ANY full pixels, we treat as Full?
        // Or simple majority? 
        // "Maioria" matches previous logic.
        if full_pixels >= partial_pixels {
            CoverageStatus::Full
        } else {
            CoverageStatus::Partial
        }
    }
}
