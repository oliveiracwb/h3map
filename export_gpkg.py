import sqlite3
import pandas as pd
import geopandas as gpd
from shapely.geometry import Polygon
import h3
import os
import argparse

# Configuration
DB_PATH = 'racer.db'
OUTPUT_GPKG = 'racer_output.gpkg'

def main():
    parser = argparse.ArgumentParser(description='Export Racer DB to GeoPackage')
    parser.add_argument('-H', '--h3-parent', type=str, help='Filter by H3 Parent Index (e.g. 84a8917ffffffff)', dest='parent_hex')
    parser.add_argument('-d', '--db', type=str, default=DB_PATH, help='Input Database path')
    parser.add_argument('-o', '--output', type=str, default=OUTPUT_GPKG, help='Output GPKG path')
    
    args = parser.parse_args()
    
    if not os.path.exists(args.db):
        print(f"Error: Database '{args.db}' not found.")
        return

    print(f"Reading data from {args.db}...")
    conn = sqlite3.connect(args.db)
    
    try:
        if args.parent_hex:
            parent = args.parent_hex.strip()
            print(f"Filtering by Parent Hex: {parent}")

            # 1. Determine DB Resolution (sample 1 row)
            cursor = conn.cursor()
            cursor.execute("SELECT h3_index FROM hex_coverage LIMIT 1")
            row = cursor.fetchone()
            
            if not row:
                print("Database is empty.")
                return

            sample_hex = row[0]
            if hasattr(h3, 'get_resolution'):
                db_res = h3.get_resolution(sample_hex)
                parent_res = h3.get_resolution(parent)
            else:
                db_res = h3.h3_get_resolution(sample_hex)
                parent_res = h3.h3_get_resolution(parent)
            
            print(f"Detected DB Resolution: {db_res}, Filter Resolution: {parent_res}")

            if db_res < parent_res:
                print("Error: Database resolution is coarser than filter resolution. Cannot contain child cells.")
                return

            # 2. Generate Candidate Children
            if db_res == parent_res:
                candidates = [parent]
            else:
                # Generate children to target res
                if hasattr(h3, 'cell_to_children'):
                    candidates = h3.cell_to_children(parent, res=db_res)
                else:
                    candidates = h3.h3_to_children(parent, res=db_res)
            
            # 3. Query DB using IN clause (Optimized)
            candidates_list = list(candidates)
            print(f"Searching for {len(candidates_list)} potential children directly in DB (Index Seek)...")
            
            # Chunking to be safe with SQL limits if list is huge
            chunk_size = 900 
            all_dfs = []
            
            for i in range(0, len(candidates_list), chunk_size):
                chunk = candidates_list[i:i+chunk_size]
                placeholders = ','.join(['?'] * len(chunk))
                query = f"SELECT h3_index, data_value FROM hex_coverage WHERE h3_index IN ({placeholders})"
                chunk_df = pd.read_sql_query(query, conn, params=chunk)
                all_dfs.append(chunk_df)
                
            if all_dfs:
                df = pd.concat(all_dfs, ignore_index=True)
            else:
                df = pd.DataFrame()
                
            print(f"Found {len(df)} matching hexagons.")

        else:
            # Full Load
            print("Loading full database...")
            df = pd.read_sql_query("SELECT h3_index, data_value FROM hex_coverage", conn)
            
    except Exception as e:
        print(f"Error reading database: {e}")
        return
    finally:
        conn.close()

    if df.empty:
        print("No hexagons remained after filtering/loading.")
        return

    print(f"Processing {len(df)} hexagons...")
    
    # Define function to create geometry
    def get_geometry(h3_idx):
        try:
            h3_idx = str(h3_idx).strip()
            
            # H3 v4+ API
            if hasattr(h3, 'cell_to_boundary'):
                coords_lat_lon = h3.cell_to_boundary(h3_idx)
            # H3 v3 API
            elif hasattr(h3, 'h3_to_geo_boundary'):
                coords_lat_lon = h3.h3_to_geo_boundary(h3_idx)
            else:
                return None
            
            # Swap (Lat, Lon) -> (Lon, Lat)
            coords_lon_lat = [(lon, lat) for lat, lon in coords_lat_lon]
            
            return Polygon(coords_lon_lat)
        except Exception as e:
            # print(f"Error converting '{h3_idx}': {e}")
            return None

    # Apply conversion
    df['geometry'] = df['h3_index'].apply(get_geometry)

    # Filter invalid geometries
    valid_gdf = df[df['geometry'].notna()]
    
    print(f"Generated {len(valid_gdf)} valid geometries.")

    if valid_gdf.empty:
        print("Error: Could not generate valid geometries.")
        return

    # Create GeoDataFrame
    gdf = gpd.GeoDataFrame(valid_gdf, geometry='geometry')
    gdf.set_crs(epsg=4326, inplace=True)

    print(f"Writing to {args.output}...")
    try:
        gdf.to_file(args.output, driver="GPKG")
        print(f"Success! {args.output} created.")
    except Exception as e:
        print(f"Error writing GeoPackage: {e}")

if __name__ == "__main__":
    main()
