import h3
import argparse
import json
import sys

def main():
    parser = argparse.ArgumentParser(description='Convert Lat/Lon to H3 and list neighbors.')
    parser.add_argument('lat', type=float, help='Latitude')
    parser.add_argument('lon', type=float, help='Longitude')
    parser.add_argument('res', type=int, help='H3 Resolution (0-15)')
    parser.add_argument('-k', '--k-ring', type=int, default=1, help='Neighbor logical distance (default 1)')
    
    args = parser.parse_args()

    try:
        # Determine API version logic
        # V4 uses lat_lng_to_cell, V3 uses geo_to_h3
        if hasattr(h3, 'lat_lng_to_cell'):
             center_hex = h3.lat_lng_to_cell(args.lat, args.lon, args.res)
        elif hasattr(h3, 'geo_to_h3'):
             center_hex = h3.geo_to_h3(args.lat, args.lon, args.res)
        else:
             print("Error: Could not find lat/lon conversion function in h3 lib.", file=sys.stderr)
             return

        # Get Neighbors (K-Ring)
        # V4 uses grid_disk, V3 uses k_ring
        if hasattr(h3, 'grid_disk'):
            neighbors = h3.grid_disk(center_hex, args.k_ring)
        elif hasattr(h3, 'k_ring'):
            neighbors = h3.k_ring(center_hex, args.k_ring)
        else:
            neighbors = set()

        # Output Structure
        output = {
            "origin": {
                "lat": args.lat,
                "lon": args.lon,
                "res": args.res,
                "h3_index": center_hex
            },
            "k_ring_distance": args.k_ring,
            "neighbors_count": len(neighbors),
            "neighbors": list(neighbors)
        }

        print(json.dumps(output, indent=2))

    except Exception as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)

if __name__ == "__main__":
    main()
