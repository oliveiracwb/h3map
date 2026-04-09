import struct
import math

width = 200
height = 200
filename = "synthetic_rot.tif"
tab_filename = "synthetic_rot.tab"

# simple uncompressed grayscale TIFF writer
def write_tif(fname, w, h, data):
    with open(fname, "wb") as f:
        # Header: II (little endian), 42, offset 8
        f.write(b"II\x2a\x00\x08\x00\x00\x00")
        
        # Directory count (12 entries)
        num_tags = 12
        f.write(struct.pack("<H", num_tags))
        
        # Tags...
        # 256 ImageWidth
        f.write(struct.pack("<HHII", 256, 3, 1, w))
        # 257 ImageLength
        f.write(struct.pack("<HHII", 257, 3, 1, h))
        # 258 BitsPerSample (8)
        f.write(struct.pack("<HHII", 258, 3, 1, 8))
        # 259 Compression (1 = None)
        f.write(struct.pack("<HHII", 259, 3, 1, 1))
        # 262 PhotometricInterpretation (1 = BlackIsZero)
        f.write(struct.pack("<HHII", 262, 3, 1, 1))
        # 273 StripOffsets (data starts after header + tags)
        # Header(8) + Num(2) + 12*12(144) + Next(4) = 158. 
        # But we need to put values for some tags if > 4 bytes. 
        # Here everything fits in 4 bytes or we put data after.
        # Let's put data at offset 200 to be safe
        f.write(struct.pack("<HHII", 273, 4, 1, 200)) 
        # 277 SamplesPerPixel (1)
        f.write(struct.pack("<HHII", 277, 3, 1, 1))
        # 278 RowsPerStrip (h)
        f.write(struct.pack("<HHII", 278, 3, 1, h))
        # 279 StripByteCounts (w*h)
        f.write(struct.pack("<HHII", 279, 4, 1, w*h))
        # 282 XResolution (1) -> Offset 160
        f.write(struct.pack("<HHII", 282, 5, 1, 160))
        # 283 YResolution (1) -> Offset 168
        f.write(struct.pack("<HHII", 283, 5, 1, 168))
        # 296 ResolutionUnit (1)
        f.write(struct.pack("<HHII", 296, 3, 1, 1))

        # Next IFD (0)
        f.write(b"\x00\x00\x00\x00")
        
        # Write Resolution values at 160 and 168
        # (check file position, we are at 8 + 2 + 144 + 4 = 158)
        f.write(b"\x00\x00") # Pad to 160
        f.write(struct.pack("<II", 72, 1)) # XRes 72/1
        f.write(struct.pack("<II", 72, 1)) # YRes 72/1
        
        # Pad to 200
        while f.tell() < 200:
            f.write(b"\x00")

        # Write Data
        f.write(data)

# Generate Data: 255 Background, Rotated Rectangle 254
# Center (100, 100). Rect 60x100. Rotated 45 degrees.
raw_data = bytearray([255] * (width * height))

cx, cy = 100, 100
angle = math.radians(45)
cos_a = math.cos(angle)
sin_a = math.sin(angle)

half_w = 30
half_h = 50

for y in range(height):
    for x in range(width):
        # Translate to origin
        tx = x - cx
        ty = y - cy
        
        # Rotate inverse
        rx = tx * cos_a + ty * sin_a
        ry = -tx * sin_a + ty * cos_a
        
        if -half_w <= rx <= half_w and -half_h <= ry <= half_h:
            idx = y * width + x
            raw_data[idx] = 254

write_tif(filename, width, height, raw_data)
print(f"Created {filename}")

# Generate TAB
# Let's define a Geo Transform.
# TopLeft (0,0) -> Lat -22.0, Lon -43.0
# BottomRight (200,200) -> Lat -22.02, Lon -42.98
# But let's add some "shear" or rotation in the geo mapping too to test OLS.
# Actually, the TAB just maps Pixel -> Geo.
# Let's map 3 corners.
# (0,0) -> (-43.0, -22.0)
# (200,0) -> (-42.98, -22.0)
# (0,200) -> (-43.0, -22.02)
# This is simple north-up. 
# Let's make it slightly rotated in Geo space to simulate the user's issue?
# (0,0) -> (-43.0, -22.0)
# (200,0) -> (-42.98, -22.01) (Slight drift down)
# (0,200) -> (-43.01, -22.02) (Slight drift left)

pts = [
    (-43.0, -22.0, 0, 0),
    (-42.98, -22.01, 200, 0),
    (-43.01, -22.02, 0, 200),
    (-42.99, -22.03, 200, 200) # 4th point for OLS robustness
]

with open(tab_filename, "w") as f:
    f.write("!table\n")
    f.write("  !version 300\n")
    f.write("!charset WindowsLatin1\n\n")
    f.write("Definition Table\n")
    f.write("  Type RASTER\n")
    f.write(f"  ({pts[0][0]},{pts[0][1]}) (0,0) Label \"TL\",\n")
    f.write(f"  ({pts[1][0]},{pts[1][1]}) (200,0) Label \"TR\",\n")
    f.write(f"  ({pts[2][0]},{pts[2][1]}) (0,200) Label \"BL\",\n")
    f.write(f"  ({pts[3][0]},{pts[3][1]}) (200,200) Label \"BR\"\n")
    f.write("  CoordSys Earth Projection 1, 104\n")

print(f"Created {tab_filename}")
