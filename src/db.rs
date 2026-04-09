use rusqlite::{params, Connection, Result};
use std::path::Path;

pub struct DbManager {
    conn: Connection,
}

impl DbManager {

    pub fn new<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path)?;
        Ok(DbManager { conn })
    }

    pub fn init(&self) -> Result<()> {
        // 1. Initialize GPKG Standard Tables
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS gpkg_spatial_ref_sys (
                srs_name TEXT NOT NULL,
                srs_id INTEGER NOT NULL PRIMARY KEY,
                organization TEXT NOT NULL,
                organization_coordsys_id INTEGER NOT NULL,
                definition TEXT NOT NULL,
                description TEXT
            );

            INSERT OR IGNORE INTO gpkg_spatial_ref_sys VALUES (
                'WGS 84', 
                4326, 
                'EPSG', 
                4326, 
                'GEOGCS[\"WGS 84\",DATUM[\"WGS_1984\",SPHEROID[\"WGS 84\",6378137,298.257223563,AUTHORITY[\"EPSG\",\"7030\"]],AUTHORITY[\"EPSG\",\"6326\"]],PRIMEM[\"Greenwich\",0,AUTHORITY[\"EPSG\",\"8901\"]],UNIT[\"degree\",0.0174532925199433,AUTHORITY[\"EPSG\",\"9122\"]],AUTHORITY[\"EPSG\",\"4326\"]]', 
                ''
            );

            CREATE TABLE IF NOT EXISTS gpkg_contents (
                table_name TEXT NOT NULL PRIMARY KEY,
                data_type TEXT NOT NULL,
                identifier TEXT UNIQUE,
                description TEXT DEFAULT '',
                last_change DATETIME NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
                min_x DOUBLE,
                min_y DOUBLE,
                max_x DOUBLE,
                max_y DOUBLE,
                srs_id INTEGER
            );

            CREATE TABLE IF NOT EXISTS gpkg_geometry_columns (
                table_name TEXT NOT NULL,
                column_name TEXT NOT NULL,
                geometry_type_name TEXT NOT NULL,
                srs_id INTEGER NOT NULL,
                z TINYINT NOT NULL,
                m TINYINT NOT NULL,
                CONSTRAINT pk_geom_cols PRIMARY KEY (table_name, column_name),
                CONSTRAINT fk_gc_tn FOREIGN KEY (table_name) REFERENCES gpkg_contents(table_name),
                CONSTRAINT fk_gc_srs FOREIGN KEY (srs_id) REFERENCES gpkg_spatial_ref_sys(srs_id)
            );

            CREATE TABLE IF NOT EXISTS racer_cells (
                id INTEGER PRIMARY KEY,
                h3_index TEXT UNIQUE,
                geom BLOB,
                data_value INTEGER
            );
            
            INSERT OR REPLACE INTO gpkg_contents (table_name, data_type, identifier, srs_id) 
            VALUES ('racer_cells', 'features', 'racer_cells', 4326);

            INSERT OR REPLACE INTO gpkg_geometry_columns (table_name, column_name, geometry_type_name, srs_id, z, m)
            VALUES ('racer_cells', 'geom', 'POLYGON', 4326, 0, 0);
            "
        )?;
        Ok(())
    }

    pub fn begin_transaction(&mut self) -> Result<()> {
        self.conn.execute("BEGIN TRANSACTION", [])?;
        Ok(())
    }

    pub fn commit_transaction(&mut self) -> Result<()> {
        self.conn.execute("COMMIT", [])?;
        Ok(())
    }




    pub fn insert_gpkg_cell(&mut self, h3_idx: u64, wkb: &[u8], value: i32) -> Result<()> {
        let h3_str = format!("{:x}", h3_idx);

        // Create GeoPackage Binary Header (Standard)
        // Little Endian (0x01), SRS 4326.
        // Magic 0x47 0x50 (GP) 0x00 (ver) 0x01 (flags: little endian, empty envelope) -> actually 0x01 is binary 00000001
        
        // Header:
        // Magic: 0x47 0x50 (2 bytes)
        // Version: 0x00 (1 byte)
        // Flags: 0x01 (1 byte) - 00000001 (Little Endian, Envelope Empty? No, 1 means Envelope is Empty? 
        //  Bit 0: 0=Big, 1=Little. 
        //  Bits 1-3: Envelope. 0=None. 
        // So 0x01 is Little, No Envelope.
        
        let mut geom_blob = Vec::with_capacity(8 + wkb.len());
        geom_blob.push(0x47);
        geom_blob.push(0x50);
        geom_blob.push(0x00);
        geom_blob.push(0x01); // Little Endian, No Envelope
        
        let srs = 4326i32;
        geom_blob.extend_from_slice(&srs.to_le_bytes());

        // Append WKB
        geom_blob.extend_from_slice(wkb);

        self.conn.execute(
            "INSERT OR REPLACE INTO racer_cells (h3_index, geom, data_value) VALUES (?1, ?2, ?3)",
            params![h3_str, geom_blob, value],
        )?;
        Ok(())
    }
}
