use anyhow::{Result, Context};
use clap::Parser;
use std::collections::{HashMap, BTreeMap};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;
use walkdir::WalkDir;

mod raster;
mod h3_gen;
mod db;

use raster::geotiff::{GeoTiff, CoverageStatus};
use db::DbManager;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Root directory containing subfolders with GeoTIFFs
    #[arg(short, long)]
    input_dir: PathBuf,

    /// H3 Resolution (default 7)
    #[arg(short, long, default_value_t = 7)]
    resolution: u8,

    /// Window size for erosion/dilation check (e.g. 1 = 1x1 pixel, 3 = 3x3)
    #[arg(short, long, default_value_t = 1)]
    window: i32,

    /// Coverage Threshold (0.0 to 1.0). If set, uses polygon scan. Default 0.35.
    #[arg(short, long, default_value_t = 0.35)]
    threshold: f32,

    /// Diagnose a specific H3 Index (debug mode)
    #[arg(long)]
    diagnose: Option<String>,

    /// Diagnose a specific Lat/Lon (e.g. --diagnose-point -19.1 -40.0)
    #[arg(long, num_args = 2, allow_hyphen_values = true)]
    diagnose_point: Option<Vec<f64>>,

    /// Output GeoPackage path
    #[arg(short, long, default_value = "racer_db.gpkg")]
    db: PathBuf,
}

fn main() -> Result<()> {
    let args = Args::parse();

    // 0. DIAGNOSTIC MODE
    let target_h3 = if let Some(coords) = &args.diagnose_point {
        if coords.len() != 2 { anyhow::bail!("--diagnose-point requires LAT LON"); }
        let lat = coords[0];
        let lon = coords[1];
        let ll = h3o::LatLng::new(lat, lon)?;
        let cell = ll.to_cell(h3o::Resolution::try_from(args.resolution)?);
        println!("=== DIAGNOSTIC POINT ===");
        println!("Input: {}, {}", lat, lon);
        println!("Resolved H3 (Res {}): {}", args.resolution, cell.to_string());
        Some(cell.to_string())
    } else {
        args.diagnose.clone()
    };

    if let Some(h3_str) = target_h3 {
        println!("=== DIAGNOSTIC MODE ===");
        println!("Target H3: {}", h3_str);
        println!("Input Dir: {:?}", args.input_dir); // Debug print
        
        let h3_clean = h3_str.trim_start_matches("0x");
        let h3_idx = u64::from_str_radix(h3_clean, 16).map_err(|e| anyhow::anyhow!("Invalid H3 Index (Hex): {}", e))?;
        let cell = h3o::CellIndex::try_from(h3_idx).map_err(|_| anyhow::anyhow!("Invalid Cell Index"))?;
        let boundary = cell.boundary(); // iterator of LatLng
        
        // Convert boundary to Geo Polygon for point-in-poly check
        use geo::{Polygon, LineString, Coord, Point, Contains};
        let coords: Vec<Coord<f64>> = boundary.iter().map(|ll| Coord { x: ll.lng(), y: ll.lat() }).collect();
        let poly = Polygon::new(LineString::new(coords.clone()), vec![]);
        
        println!("Cell Boundary (Lat, Lon):");
        for c in &coords {
            println!("  ({}, {})", c.y, c.x);
        }

        if !args.input_dir.exists() {
             anyhow::bail!("Input directory does not exist: {:?}", args.input_dir);
        }

        // Scan all TIFFs
        let root_entries = std::fs::read_dir(&args.input_dir)
            .context(format!("Failed to read input directory {:?}", args.input_dir))?;
            
        for entry in root_entries.filter_map(|e| e.ok()) {
            let path = entry.path();
             scan_dir_for_diagnose(path, &poly, h3_idx, args.window)?;
        }
        return Ok(());
    }

    let start_time = Instant::now();

    println!("Starting Racer V3.1 (Pure GeoPackage)...");
    println!("Root Input: {:?}", args.input_dir);
    println!("Resolution: {}", args.resolution);
    println!("Output: {:?}", args.db);

    // 1. Scan Layers
    let mut layer_map: BTreeMap<String, u32> = BTreeMap::new();
    let mut next_layer_idx = 0;

    let root_entries = std::fs::read_dir(&args.input_dir)
        .context(format!("Failed to read input directory {:?}", args.input_dir))?;

    for entry in root_entries {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            let folder_name = path.file_name().unwrap().to_string_lossy().to_string();
            if folder_name.starts_with('.') { continue; }
            
            // Limit: 32 bits / 2 bits per layer = 16 layers max for u32.
            if next_layer_idx >= 16 {
                println!("Warning: Max 16 layers supported in u32 mode. Skipping {}", folder_name);
                continue;
            }
            
            layer_map.insert(folder_name, next_layer_idx);
            next_layer_idx += 1;
        }
    }

    if layer_map.is_empty() {
        println!("No subdirectories found. Treating root as single layer 'default' (ID 0).");
        layer_map.insert("default".to_string(), 0);
    }

    println!("Found {} layers:", layer_map.len());
    for (name, id) in &layer_map {
        println!("  - {}: ID {} (Bits {}-{})", name, id, id*2, id*2+1);
    }

    // 2. Process Files
    // Global Coverage Map: H3Index (u64) -> BitMask
    let mut global_coverage: HashMap<u64, u32> = HashMap::new();

    for (layer_name, layer_id) in &layer_map {
        let layer_path = if layer_name == "default" {
            args.input_dir.clone()
        } else {
            args.input_dir.join(layer_name)
        };

        println!("\nScanning Layer: '{}' (ID {}) in {:?}", layer_name, layer_id, layer_path);

        // Layer Accumulator: H3Index -> (TotalSignal, IndoorSignal, PolyPixels)
        let mut layer_stats: HashMap<u64, (u32, u32, u32)> = HashMap::new();

        let walker = WalkDir::new(&layer_path).follow_links(true);
        let mut files_processed = 0;
        
        for entry in walker.into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if let Some(ext) = path.extension() {
                let ext_str = ext.to_string_lossy().to_lowercase();
                if ext_str == "tif" || ext_str == "tiff" {
                    if args.threshold > 0.0 {
                         // Determine Type: IND or OUT (Default OUT)
                         let fname = path.file_name().unwrap().to_string_lossy().to_uppercase();
                         let is_indoor = fname.contains("IND");
                         
                         if let Err(e) = accumulate_file_stats(path, args.resolution, is_indoor, &mut layer_stats) {
                             println!("    Error processing file: {}", e);
                         }
                    } else {
                         // Fast Mode (Legacy) - Direct to Global
                         if let Err(e) = process_file_legacy(path, *layer_id, args.resolution, args.window, &mut global_coverage) {
                             println!("    Error processing file: {}", e);
                         }
                    }
                    files_processed += 1;
                }
            }
        }
        
        // Finalize Layer (Threshold Mode)
        if args.threshold > 0.0 {
             let shift = layer_id * 2;
             let bit_presence = 1 << shift;
             let bit_quality  = 1 << (shift + 1);
             let mut layer_added = 0;

             for (h3_idx, (total_signal, indoor_signal, poly_pixels)) in layer_stats {
                 if poly_pixels == 0 { continue; }
                 
                 // 1. Coverage Ratio (Total Signal / Poly Area)
                 // "Se mais que ~35% dos pixels estiver marcado"
                 let coverage_ratio = total_signal as f32 / poly_pixels as f32;
                 
                 if coverage_ratio >= args.threshold { // Default 0.35
                     // 2. Indoor Ratio (Indoor Signal / Total Signal)
                     // "Se houver >50% desses pixels pintados oriundos de arquivos IND"
                     
                     let indoor_ratio = if total_signal > 0 {
                         indoor_signal as f32 / total_signal as f32
                     } else { 0.0 };
                     
                     let bits = if indoor_ratio > 0.5 {
                         bit_presence | bit_quality // FULL (IND dominated)
                     } else {
                         bit_presence // PARTIAL (OUT dominated)
                     };
                     
                     *global_coverage.entry(h3_idx).or_insert(0) |= bits;
                     layer_added += 1;
                 }
             }
             println!("  Layer Summary: {} files, {} cells finalized.", files_processed, layer_added);
        } else {
             println!("  Layer Summary: {} files processed (Fast Mode).", files_processed);
        }
    }

    // 3. Export to GeoPackage
    println!("\nExporting {} cells to GeoPackage {:?}...", global_coverage.len(), args.db);
    
    // Ensure extension is .gpkg if unclear? But user trusts us.
    let mut db = DbManager::new(&args.db)?;
    db.init()?;
    db.begin_transaction()?;
    
    let mut saved_count = 0;
    
    for (h3_idx, mask) in global_coverage {
        // Generate Geometry
        if let Ok(wkb) = h3_gen::get_h3_polygon_wkb(h3_idx) {
            db.insert_gpkg_cell(h3_idx, &wkb, mask as i32)?;
            saved_count += 1;
        }
    }
    
    db.commit_transaction()?;

    // 4. Generate Legend
    let legend_path = args.db.with_file_name("legend_h3.txt");
    let mut legend_file = File::create(&legend_path)?;
    writeln!(legend_file, "LayerID\tLayerName\tPresenceBit\tQualityBit\tMaskExamples")?;
    for (name, id) in &layer_map {
        // Bit 0: Presence (1 << (id*2))
        // Bit 1: Quality  (1 << (id*2+1))
        let pattern_partial = 1 << (id*2); // Only presence bit
        let pattern_full    = (1 << (id*2)) | (1 << (id*2+1));
        writeln!(legend_file, "{}\t{}\t{}\t{}\tPartial={:b}, Full={:b}", 
            id, name, id*2, id*2+1, pattern_partial, pattern_full)?;
    }

    println!("Done in {:.2?}.", start_time.elapsed());
    println!("Saved {} H3 cells.", saved_count);
    println!("Legend details written to {:?}", legend_path);

    Ok(())
}

fn process_file_legacy(
    tiff_path: &Path, 
    layer_id: u32, 
    res: u8, 
    window_size: i32, 
    coverage_map: &mut HashMap<u64, u32>
) -> Result<()> {
    // ... Old process_file logic for window ...
    // Re-implementing simplified version to avoid huge diff context issues
    let mut tab_path = tiff_path.to_path_buf();
    tab_path.set_extension("tab");
    let tab_file = if tab_path.exists() { Some(tab_path.as_path()) } else { None };

    let tiff = GeoTiff::open(tiff_path, tab_file).context("Failed to open TIFF")?;
    let bounds = tiff.get_bounds();
    let cells = h3_gen::generate_h3_cells(bounds, res)?;

    let shift = layer_id * 2;
    let bit_presence = 1 << shift;
    let bit_quality  = 1 << (shift + 1);

    for cell in cells {
        if let Ok((lat, lon)) = h3_gen::get_centroid(cell) {
             match tiff.check_window_coverage(lat, lon, window_size) {
                 CoverageStatus::Full => { *coverage_map.entry(cell).or_insert(0) |= bit_presence | bit_quality; },
                 CoverageStatus::Partial => { *coverage_map.entry(cell).or_insert(0) |= bit_presence; },
                 _ => {}
             }
        }
    }
    Ok(())
}

fn accumulate_file_stats(
    tiff_path: &Path,
    res: u8,
    is_indoor: bool,
    stats: &mut HashMap<u64, (u32, u32, u32)>
) -> Result<()> {
    let mut tab_path = tiff_path.to_path_buf();
    tab_path.set_extension("tab");
    let tab_file = if tab_path.exists() { Some(tab_path.as_path()) } else { None };

    let tiff = GeoTiff::open(tiff_path, tab_file).context("Failed to open TIFF")?;
    let bounds = tiff.get_bounds();
    let cells = h3_gen::generate_h3_cells(bounds, res)?;

    use geo::{Polygon, LineString, Coord, Contains, BoundingRect};
    
    for cell in cells {
         let cell_obj = h3o::CellIndex::try_from(cell)?;
         let boundary = cell_obj.boundary();
         let coords: Vec<Coord<f64>> = boundary.iter().map(|ll| Coord { x: ll.lng(), y: ll.lat() }).collect();
         let poly = Polygon::new(LineString::new(coords), vec![]);
         
         let p_bbox = poly.bounding_rect().unwrap();
         let (p1x, p1y) = tiff.lat_lon_to_pixel(p_bbox.min().y, p_bbox.min().x);
         let (p2x, p2y) = tiff.lat_lon_to_pixel(p_bbox.max().y, p_bbox.max().x);
         
         // Scan the logical Bounding Box of the Polygon (in Pixel Space)
         let min_x = p1x.min(p2x);
         let max_x = p1x.max(p2x);
         let min_y = p1y.min(p2y);
         let max_y = p1y.max(p2y);
         
         let entry = stats.entry(cell).or_insert((0,0,0));
         
         // Only calculate poly_pixels (Denominator) if not set yet, or if we find a larger one (sanity check)
         // Actually, we must recalculate it effectively each time? No, it's expensive.
         // Let's assume resolution is constant. We can calculate it once per cell if entry.2 == 0.
         let need_denom = entry.2 == 0;
         
         let mut full_poly_pixels = 0;
         let mut local_total = 0;
         let mut local_indoor = 0;
         
         for y in min_y..=max_y {
            for x in min_x..=max_x {
                 // Check if Pixel Center is in Polygon
                 let (lat, lon) = tiff.pixel_to_lat_lon(x as f64 + 0.5, y as f64 + 0.5);
                 let pt = geo::Point::new(lon, lat);
                 
                 if poly.contains(&pt) {
                     if need_denom { full_poly_pixels += 1; }
                     
                     // Only check value if inside Image Bounds
                     if x >= 0 && y >= 0 {
                         if let Some(val) = tiff.get_pixel(x as u32, y as u32) {
                             if val != 255 {
                                 local_total += 1;
                                 if is_indoor { local_indoor += 1; }
                             }
                         }
                     }
                 }
            }
         }
         
         entry.0 += local_total;
         entry.1 += local_indoor;
         if need_denom { entry.2 = full_poly_pixels; }
    }
    Ok(())
}

fn scan_dir_for_diagnose(path: PathBuf, poly: &geo::Polygon<f64>, h3_idx: u64, window: i32) -> Result<()> {
    if path.is_dir() {
        // println!("Scanning Dir: {:?}", path);
        for entry in std::fs::read_dir(&path)? {
            let entry = entry?;
            scan_dir_for_diagnose(entry.path(), poly, h3_idx, window)?;
        }
    } else {
        if let Some(ext) = path.extension() {
            let ext_str = ext.to_string_lossy().to_lowercase();
            if ext_str == "tif" || ext_str == "tiff" {
                 diagnose_file(&path, poly, h3_idx, window)?;
            }
        }
    }
    Ok(())
}

fn diagnose_file(path: &Path, poly: &geo::Polygon<f64>, h3_idx: u64, window: i32) -> Result<()> {
    use geo::Contains;
    
    // Try to open GeoTiff
    let tab_path = path.with_extension("tab");
    let tiff_res = if tab_path.exists() {
        raster::geotiff::GeoTiff::open(path, Some(&tab_path))
    } else {
        return Ok(());
    };

    let tiff = match tiff_res {
        Ok(t) => t,
        Err(_) => return Ok(()),
    };
    
    // Check bbox intersection first
    let (min_lat, min_lon, max_lat, max_lon) = tiff.get_bounds();
    use geo::BoundingRect;
    let p_bbox = poly.bounding_rect().unwrap();
    
    // Simple intersection check
    if p_bbox.min().x > max_lon || p_bbox.max().x < min_lon ||
       p_bbox.min().y > max_lat || p_bbox.max().y < min_lat {
           return Ok(());
    }

    println!("\n========================================================");
    println!("Checking File: {:?}", path);
    println!("Transforms: {:?}", tiff.transform);
    
    // 1. Centroid Analysis (The "Convolution" Center)
    if let Ok((c_lat, c_lon)) = h3_gen::get_centroid(h3_idx) {
        println!("\n--- Centroid Analysis ---");
        println!("Centroid Geo: ({:.6}, {:.6})", c_lat, c_lon);
        
        let (cx, cy) = tiff.lat_lon_to_pixel(c_lat, c_lon);
        println!("Centroid Pixel: ({}, {})", cx, cy);
        
        // Dump Window
        let half_w = if window < 1 { 0 } else { window / 2 }; // e.g. 5 -> 2. -2..+2
        println!("Window Dump (Size {} -> radius {}):", window, half_w);
        
        for dy in -half_w..=half_w {
             let py = cy + dy;
             let mut row_str = String::new();
             for dx in -half_w..=half_w {
                 let px = cx + dx;
                 if px >= 0 && py >= 0 {
                     if let Some(val) = tiff.get_pixel(px as u32, py as u32) {
                         row_str.push_str(&format!("{:3} ", val));
                     } else {
                         row_str.push_str("OUT ");
                     }
                 } else {
                     row_str.push_str("OUT ");
                 }
             }
             if dy == 0 { row_str.push_str(" <- CENTER"); }
             println!("  {}", row_str);
        }
    }

    // 2. Full Polygon Scan
    println!("\n--- Full Polygon Scan ---");
    let (p1x, p1y) = tiff.lat_lon_to_pixel(p_bbox.min().y, p_bbox.min().x);
    let (p2x, p2y) = tiff.lat_lon_to_pixel(p_bbox.max().y, p_bbox.max().x);
    
    let min_x = p1x.min(p2x);
    let max_x = p1x.max(p2x);
    let min_y = p1y.min(p2y);
    let max_y = p1y.max(p2y);
    
    println!("Scan Bounds: X[{}..{}], Y[{}..{}]", min_x, max_x, min_y, max_y);
    
    let mut stats: HashMap<u8, u32> = HashMap::new();
    let mut total_inside = 0;
    
    for y in min_y..=max_y {
        for x in min_x..=max_x {
             let (lat, lon) = tiff.pixel_to_lat_lon(x as f64 + 0.5, y as f64 + 0.5);
             let pt = geo::Point::new(lon, lat);
             
             if poly.contains(&pt) {
                  if x >= 0 && y >= 0 {
                      if let Some(val) = tiff.get_pixel(x as u32, y as u32) {
                          *stats.entry(val).or_insert(0) += 1;
                          total_inside += 1;
                      }
                  }
             }
        }
    }
    
    println!("Total Pixels Inside Poly: {}", total_inside);
    println!("Values Found:");
    
    // Sort keys for better reading
    let mut keys: Vec<u8> = stats.keys().cloned().collect();
    keys.sort();
    
    let mut valid_count = 0;
    
    for k in keys {
        let label = match k {
            254 => { valid_count += stats[&k]; "Full Coverage (Land)" },
            0 => "Partial Coverage (Sea/Cloud)",
            255 => "Background (No Data)",
            _ => "Noise/Anti-aliasing"
        };
        println!("  Value {:3}: {:6} pixels  [{}]", k, stats[&k], label);
    }
    
    if total_inside > 0 {
        let is_indoor = path.to_string_lossy().to_uppercase().contains("IND");
        let signal_type = if is_indoor { "INDOOR" } else { "OUTDOOR" };
        println!("\n--- Signal Type: {} ---", signal_type);
        
        let valid_signal_count = valid_count + stats.get(&0).unwrap_or(&0); // 254 + 0 (Both count as signal)
        let coverage_ratio = valid_signal_count as f32 / total_inside as f32; // Presence (threshold 0.35)
        
        // Indoor contribution (if this file is indoor, all its signal is indoor)
        let indoor_signal_count = if is_indoor { valid_signal_count } else { 0 };
        // We can't know global indoor ratio from single file, but we can simulate the single-file contribution
        
        println!("  Signal Pixels (Any): {}", valid_signal_count);
        println!("  Total Pixels:        {}", total_inside);
        println!("  Coverage Ratio:      {:.2}%  (Needs >= 35.0%)", coverage_ratio * 100.0);
        
        if coverage_ratio >= 0.35 {
             println!("  [1/2] Presence Check: PASS");
             
             // Check Indoor dominance
             // Note: In single file diagnosis, if it's OUTDOOR, indoor_ratio is 0. If INDOOR, it's 100%.
             // Real logic aggregates layers.
             let indoor_ratio = if valid_signal_count > 0 { indoor_signal_count as f32 / valid_signal_count as f32 } else { 0.0 };
             println!("  Indoor Share:        {:.2}% (Needs > 50% for Full)", indoor_ratio * 100.0);
             
             if indoor_ratio > 0.5 {
                 println!("  Result: ACCEPTED (Full/Quality)");
             } else {
                 println!("  Result: ACCEPTED (Partial)");
             }
        } else {
            println!("  Result: REJECTED (Insufficient Signal)");
        }
    }

    println!("========================================================");
    
    Ok(())
}
