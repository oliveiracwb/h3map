use anyhow::Result;
use h3o::{LatLng, Resolution};
use geo::{Polygon, LineString, Coord};
use h3o::geom::TilerBuilder;

pub fn generate_h3_cells(bounds: (f64, f64, f64, f64), res: u8) -> Result<Vec<u64>> {
    let (mut min_lat, mut min_lon, mut max_lat, mut max_lon) = bounds;

    // Buffer processing bounds to include edge cells (whose centers might be outside)
    // Approximate edge length in degrees (very rough, safe upper bound)
    // Res 0 ~ 10 deg, Res 10 ~ 0.001 deg. Factor 7 reduction per step? No, ~3x area, sqrt(3) width.
    // Safe bet: Res 0=15.0, dividing by 2.0 per level is conservative enough.
    // Actually, simple table is safer.
    
    let buffer = match res {
        0..=1 => 5.0,
        2..=3 => 1.0,
        4..=5 => 0.1,
        6..=8 => 0.01,
        9..=12 => 0.002, // Res 10 is here (~150m buffer)
        _ => 0.0001,
    };
    
    min_lat -= buffer;
    max_lat += buffer;
    min_lon -= buffer;
    max_lon += buffer;

    // Create geo::Polygon
    let p1 = Coord { x: min_lon, y: min_lat };
    let p2 = Coord { x: max_lon, y: min_lat };
    let p3 = Coord { x: max_lon, y: max_lat };
    let p4 = Coord { x: min_lon, y: max_lat };
    
    let line_string = LineString::new(vec![p1, p2, p3, p4, p1]);
    let polygon = Polygon::new(line_string, vec![]);

    let resolution = Resolution::try_from(res)?;
    
    // Correct usage based on docs:
    let mut tiler = TilerBuilder::new(resolution).build();
    tiler.add(polygon)?;

    let cells = tiler.into_coverage();

    Ok(cells.map(|c| u64::from(c)).collect())
}

pub fn get_centroid(h3_index: u64) -> Result<(f64, f64)> {
    let cell = h3o::CellIndex::try_from(h3_index)?;
    let ll = LatLng::from(cell);
    Ok((ll.lat(), ll.lng()))
}

pub fn get_h3_polygon_wkb(h3_index: u64) -> Result<Vec<u8>> {
    let cell = h3o::CellIndex::try_from(h3_index)?;
    
    // Manual boundary extraction to avoid version/trait confusion
    let boundary = cell.boundary(); 
    
    let mut coords = Vec::new();
    for ll in boundary.iter() {
        coords.push((ll.lng(), ll.lat()));
    }
    
    // Close the loop if needed (H3 boundary might not be closed)
    if !coords.is_empty() {
        let first = coords[0];
        let last = coords[coords.len() - 1];
        if (first.0 - last.0).abs() > 1e-9 || (first.1 - last.1).abs() > 1e-9 {
            coords.push(first);
        }
    }
    
    let points = coords.len() as u32;
    
    // GPKG Standard WKB (Header will be added in db.rs or here? standard WKB is just geom. GPKG BLOB is Header + WKB)
    // Here we generate pure WKB (Little Endian)
    // 1 byte: ByteOrder (1 = LittleEndian)
    // 4 bytes: Type (3 = Polygon)
    // 4 bytes: NumRings (1)
    // 4 bytes: NumPoints
    // Points (x, y)
    
    let mut wkb = Vec::new();
    wkb.push(1); // Little Endian
    wkb.extend_from_slice(&3u32.to_le_bytes()); // Type 3 (Polygon)
    wkb.extend_from_slice(&1u32.to_le_bytes()); // NumRings 1
    wkb.extend_from_slice(&points.to_le_bytes()); // NumPoints
    
    for (lon, lat) in coords {
        wkb.extend_from_slice(&lon.to_le_bytes());
        wkb.extend_from_slice(&lat.to_le_bytes());
    }
    
    Ok(wkb)
}
