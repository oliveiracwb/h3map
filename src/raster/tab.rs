use std::path::Path;
use std::fs;
use anyhow::{Result, Context, anyhow};
use regex::Regex;

#[derive(Debug, Clone)]
pub struct ControlPoint {
    pub lon: f64,
    pub lat: f64,
    pub pixel_x: f64,
    pub pixel_y: f64,
}

#[derive(Debug)]
pub struct TabInfo {
    pub control_points: Vec<ControlPoint>,
}

impl TabInfo {
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self> {
        let content = fs::read_to_string(path)?;
        Self::parse(&content)
    }

    pub fn parse(content: &str) -> Result<Self> {
        let mut control_points = Vec::new();
        // Regex to match lines like: (-44.998050,-18.500300) (0,0) Label "Pt 1",
        // Captures: 1: Lon, 2: Lat, 3: PixelX, 4: PixelY
        let re = Regex::new(r"\(([\d\.-]+),([\d\.-]+)\)\s+\(([\d\.]+),([\d\.]+)\)")
            .context("Failed to compile regex")?;

        for line in content.lines() {
            if let Some(caps) = re.captures(line) {
                let lon: f64 = caps[1].parse()?;
                let lat: f64 = caps[2].parse()?;
                let pixel_x: f64 = caps[3].parse()?;
                let pixel_y: f64 = caps[4].parse()?;

                control_points.push(ControlPoint {
                    lon,
                    lat,
                    pixel_x,
                    pixel_y,
                });
            }
        }

        if control_points.len() < 2 {
            return Err(anyhow!("Found fewer than 2 control points in TAB file"));
        }

        Ok(TabInfo { control_points })
    }

    /// Calculate the full affine transform coefficients using Least Squares.
    /// Maps Pixel(x,y) -> Geo(lon,lat)
    /// lon = A*x + B*y + C
    /// lat = D*x + E*y + F
    /// Returns (A, B, C, D, E, F)
    pub fn get_affine_transform(&self) -> Result<(f64, f64, f64, f64, f64, f64)> {
        let n = self.control_points.len();
        if n < 3 {
            return Err(anyhow!("Need at least 3 control points for affine transform"));
        }

        // We need to solve two systems:
        // 1. Lon = A*x + B*y + C
        // 2. Lat = D*x + E*y + F
        
        // Sums for OLS
        let mut sx = 0.0;
        let mut sy = 0.0;
        let mut sxx = 0.0;
        let mut syy = 0.0;
        let mut sxy = 0.0;
        
        let mut slon = 0.0;
        let mut slonx = 0.0;
        let mut slony = 0.0;
        
        let mut slat = 0.0;
        let mut slatx = 0.0;
        let mut slaty = 0.0;
        
        for p in &self.control_points {
             sx += p.pixel_x;
             sy += p.pixel_y;
             sxx += p.pixel_x * p.pixel_x;
             syy += p.pixel_y * p.pixel_y;
             sxy += p.pixel_x * p.pixel_y;
             
             slon += p.lon;
             slonx += p.lon * p.pixel_x;
             slony += p.lon * p.pixel_y;
             
             slat += p.lat;
             slatx += p.lat * p.pixel_x;
             slaty += p.lat * p.pixel_y;
        }

        let nf = n as f64;
        
        // Form the matrix M = [[sxx, sxy, sx], [sxy, syy, sy], [sx, sy, nf]]
        // We need to invert M to solve M * [A, B, C]^T = [slonx, slony, slon]^T
        
        // Determinant of 3x3
        // a b c
        // d e f
        // g h i
        // det = a(ei - fh) - b(di - fg) + c(dh - eg)
        
        let m11 = sxx; let m12 = sxy; let m13 = sx;
        let m21 = sxy; let m22 = syy; let m23 = sy;
        let m31 = sx;  let m32 = sy;  let m33 = nf;
        
        let det = m11*(m22*m33 - m23*m32) 
                - m12*(m21*m33 - m23*m31) 
                + m13*(m21*m32 - m22*m31);
                
        if det.abs() < 1e-12 {
            return Err(anyhow!("Singular matrix in OLS solver (points collinear?)"));
        }
        
        let inv_det = 1.0 / det;
        
        // Inverse M components needed to multiply by RHS
        // Inv = (1/det) * Adjugate
        // Adj(0,0) = (e*i - f*h) = (m22*m33 - m23*m32)
        let adj11 = m22*m33 - m23*m32;
        let adj12 = -(m12*m33 - m13*m32);
        let adj13 = m12*m23 - m13*m22;
        
        let adj21 = -(m21*m33 - m23*m31);
        let adj22 = m11*m33 - m13*m31;
        let adj23 = -(m11*m23 - m13*m21);
        
        let adj31 = m21*m32 - m22*m31;
        let adj32 = -(m11*m32 - m12*m31);
        let adj33 = m11*m22 - m12*m21;
        
        // Solve for Lon (A, B, C)
        // [A]   [adj11 adj12 adj13] [slonx]
        // [B] = [adj21 adj22 adj23] [slony] * inv_det
        // [C]   [adj31 adj32 adj33] [slon ]
        
        let a = inv_det * (adj11*slonx + adj12*slony + adj13*slon);
        let b = inv_det * (adj21*slonx + adj22*slony + adj23*slon);
        let c = inv_det * (adj31*slonx + adj32*slony + adj33*slon);
        
        // Solve for Lat (D, E, F)
        let d = inv_det * (adj11*slatx + adj12*slaty + adj13*slat);
        let e = inv_det * (adj21*slatx + adj22*slaty + adj23*slat);
        let f = inv_det * (adj31*slatx + adj32*slaty + adj33*slat);
        
        Ok((a, b, c, d, e, f))
    }
}
