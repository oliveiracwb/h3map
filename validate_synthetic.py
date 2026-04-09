import sqlite3
import struct
import math
import os

TIFF_FILE = "test_synthetic/synthetic_rot.tif"
GPKG_FILE = "synthetic_clean.gpkg"
TAB_FILE = "test_synthetic/synthetic_rot.tab"

# 1. Read TIFF Data (Simplistic reader knowing 200x200 8-bit)
# Header 8 + 2 + 144 + 4 + 12 + 8 (offsets) + 20? 
# We put data at offset 200.
def read_tif_pixel(x, y):
    with open(TIFF_FILE, "rb") as f:
        f.seek(200 + y * 200 + x)
        val = f.read(1)
        if not val: return 255 # Out of bounds
        return val[0]

# 2. Parse TAB to get Transform (Same logic as Rust to verify consistent math)
# But here we need INVERSE: Lat/Lon -> Pixel
def get_transform_inverse():
    # Hardcoded from gen_synthetic.py for truth
    # Pts:
    p0_geo = (-43.0, -22.0);   p0_px = (0, 0)
    p1_geo = (-42.98, -22.01); p1_px = (200, 0)
    p2_geo = (-43.01, -22.02); p2_px = (0, 200)
    
    # We want x = A*lon + B*lat + C
    #         y = D*lon + E*lat + F
    # Solve 3 points.
    
    # x0=0 = A(-43) + B(-22) + C
    # x1=200 = A(-42.98) + B(-22.01) + C
    # x2=0 = A(-43.01) + B(-22.02) + C
    
    # y0=0 = D(-43) + E(-22) + F
    # ...
    
    # Determinant logic again? 
    # Or just numpy if available? Assuming no numpy.
    # Let's use simple Cramer.
    
    # M = [[lon0, lat0, 1], [lon1, lat1, 1], [lon2, lat2, 1]]
    m11, m12, m13 = p0_geo[0], p0_geo[1], 1.0
    m21, m22, m23 = p1_geo[0], p1_geo[1], 1.0
    m31, m32, m33 = p2_geo[0], p2_geo[1], 1.0
    
    det = m11*(m22*m33 - m23*m32) - m12*(m21*m33 - m23*m31) + m13*(m21*m32 - m22*m31)
    
    # For X (Target: 0, 200, 0)
    # A
    d1 = 0*(m22*m33-m23*m32) - m12*(200*m33-m23*0) + m13*(200*m32-m22*0)
    # Actually let's just cheat and check specific points or iterate cells.
    # Inverse matrix is better.
    
    inv_det = 1.0 / det
    
    adj11 = m22*m33 - m23*m32
    adj12 = -(m12*m33 - m13*m32)
    adj13 = m12*m23 - m13*m22
    
    adj21 = -(m21*m33 - m23*m31)
    adj22 = m11*m33 - m13*m31
    adj23 = -(m11*m23 - m13*m21)
    
    adj31 = m21*m32 - m22*m31
    adj32 = -(m11*m32 - m12*m31)
    adj33 = m11*m22 - m12*m21

    # Row 1 of Inv * [0, 200, 0] gives A
    A = inv_det * (adj11*0 + adj12*200 + adj13*0)
    B = inv_det * (adj21*0 + adj22*200 + adj23*0)
    C = inv_det * (adj31*0 + adj32*200 + adj33*0)
    
    # Row 2 for Y (Target: 0, 0, 200)
    D = inv_det * (adj11*0 + adj12*0 + adj13*200)
    E = inv_det * (adj21*0 + adj22*0 + adj23*200)
    F = inv_det * (adj31*0 + adj32*0 + adj33*200)
    
    return (A, B, C, D, E, F)

# 3. Validation Loop
def validate():
    conn = sqlite3.connect(GPKG_FILE)
    cursor = conn.cursor()
    
    # Get all H3 indices
    cursor.execute("SELECT h3_index FROM racer_cells")
    rows = cursor.fetchall()
    
    print(f"Validating {len(rows)} cells...")
    
    A, B, C, D, E, F = get_transform_inverse()
    print(f"Inverse Transform: x={A:.2f}lon + {B:.2f}lat + {C:.2f}")
    
    errors = 0
    checked = 0
    
    # import h3.api.basic_int as h3 -- Not needed, using WKB geometry directly 
    # Try using hex string? 
    # Wait, the user environment might NOT have h3 library.
    # I can't rely on h3 python lib being installed.
    # I must assume I can't calc centroid.
    # BUT, the racer tool stores Geometry Blob! 
    # I can parse the WKB from the blob.
    
    cursor.execute("SELECT h3_index, geom FROM racer_cells")
    rows_geom = cursor.fetchall()
    
    for h3_idx, geom_blob in rows_geom:
        # GPKG Blob: Header(8 onwards) -> WKB.
        # Header is usually variable, but we wrote it fixed: 8 bytes + WKB.
        # WKB: 1 byte order, 4 byte type, 4 byte count, then points.
        # Simple Polygon: 1 + 4 + 4 + 4 (num_rings) + 4 (num_points) + points.
        # We just want one point (Centroid) approx.
        # Let's just grab the first point of the polygon ring.
        
        # Skip GPKG header (Magic 2, Ver 1, Flags 1, SRS 4) = 8 bytes?
        # Racer code: 2 + 1 + 1 + 4 = 8 bytes.
        wkb = geom_blob[8:] 
        
        # WKB: ByteOrder(1), Type(4) -> 1 (Little) + 3 (Polygon) = 01 03 00 00 00
        # Rings(4) -> 01 00 00 00 (1 ring)
        # Points(4) -> N points.
        offset = 1 + 4 + 4
        num_points = struct.unpack("<I", wkb[offset:offset+4])[0]
        offset += 4
        
        # Read all points to avg?
        sum_x, sum_y = 0.0, 0.0
        for i in range(num_points):
            px = struct.unpack("<d", wkb[offset:offset+8])[0]
            py = struct.unpack("<d", wkb[offset+8:offset+16])[0]
            sum_x += px
            sum_y += py
            offset += 16
            
        avg_lon = sum_x / num_points
        avg_lat = sum_y / num_points
        
        # Project to Pixel
        x = A*avg_lon + B*avg_lat + C
        y = D*avg_lon + E*avg_lat + F
        
        px_int = int(x)
        py_int = int(y)
        
        val = read_tif_pixel(px_int, py_int)
        
        # Strict Check: Must be 254.
        if val != 254:
            print(f"FAILURE at {h3_idx}: Geo({avg_lat:.5f}, {avg_lon:.5f}) -> Pixel({px_int}, {py_int}) = {val}")
            errors += 1
        checked += 1

    if errors == 0:
        print(f"SUCCESS: {checked} cells verified. All fall on 254 pixels.")
    else:
        print(f"FAILED: {errors} cells fell on background/noise.")

validate()
