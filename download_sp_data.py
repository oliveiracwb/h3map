"""
Script para baixar dados geoespaciais recortados para a cidade de São Paulo.
Gera GeoTIFFs prontos para uso com o Racer.

Dados baixados:
  1. CHIRPS - Precipitação mensal (pluviosidade)
  2. MapBiomas - Uso e cobertura do solo

Requisitos:
  pip install earthengine-api rasterio

Autenticação (primeira vez):
  import ee
  ee.Authenticate()
  ee.Initialize(project='seu-projeto')
"""

import ee
import io
import os
import requests
from pathlib import Path

# ============================================================
# Configuração
# ============================================================

# Região de São Paulo (bounding box aproximada)
SAO_PAULO_BBOX = {
    "type": "Polygon",
    "coordinates": [[
        [-46.82, -24.05],  # sudoeste
        [-46.35, -24.05],  # sudeste
        [-46.35, -23.35],  # nordeste
        [-46.82, -23.35],  # noroeste
        [-46.82, -24.05],  # fecha polígono
    ]]
}

# Ou use coordenadas exatas do município (GeoJSON simplificado)
SAO_PAULO_MUNICIPIO = ee.Geometry.Polygon([
    [-46.82, -23.35], [-46.35, -23.35],
    [-46.35, -24.05], [-46.82, -24.05]
])

OUTPUT_DIR = Path("sp_exemplo")
RESOLUTION = 1000  # metros (1km para exemplo; CHIRPS nativo é ~5km)


# ============================================================
# Inicialização
# ============================================================

ee.Initialize(project='seu-projeto-aqui')  # ALTERE!


# ============================================================
# 1. Pluviosidade - CHIRPS (mensal)
# ============================================================

def download_chirps_monthly(year=2025, month=1):
    """Baixa precipitação acumulada mensal do CHIRPS."""
    print(f"\n🌧️  Baixando CHIRPS - {year}/{month:02d}...")

    start_date = f"{year}-{month:02d}-01"
    end_date = f"{year}-{month:02d}-28"

    chirps = (ee.ImageCollection("UCSB-CHG/CHIRPS/DAILY")
              .filterDate(start_date, end_date)
              .select("precipitation")
              .sum()  # acumulado mensal
              .clip(SAO_PAULO_MUNICIPIO))

    # Exporta
    url = chirps.getDownloadUrl({
        "scale": RESOLUTION,
        "region": SAO_PAULO_MUNICIPIO,
        "format": "GEO_TIFF",
        "crs": "EPSG:4326",
    })

    response = requests.get(url)
    response.raise_for_status()

    # Salva
    output_folder = OUTPUT_DIR / "pluviosidade"
    output_folder.mkdir(parents=True, exist_ok=True)
    output_file = output_folder / f"pluv_acumulado_{year}{month:02d}.tif"

    with open(output_file, "wb") as f:
        f.write(response.content)

    print(f"✅ Salvo: {output_file}")
    return output_file


# ============================================================
# 2. Uso e Cobertura do Solo - MapBiomas (via Earth Engine)
# ============================================================

def download_mapbiomas_like(year=2023):
    """
    Usa dados similares ao MapBiomas disponíveis no GEE.
    MODIS Land Cover (500m) é gratuito e público.
    """
    print(f"\n🗺️  Baixando Land Cover (estilo MapBiomas)...")

    # MODIS MCD12Q1 - Land Cover Type
    modis = (ee.ImageCollection("MODIS/061/MCD12Q1")
             .filterDate(f"{year}-01-01", f"{year}-12-31")
             .first()
             .select("LC_Type1")
             .clip(SAO_PAULO_MUNICIPIO))

    url = modis.getDownloadUrl({
        "scale": 500,
        "region": SAO_PAULO_MUNICIPIO,
        "format": "GEO_TIFF",
        "crs": "EPSG:4326",
    })

    response = requests.get(url)
    response.raise_for_status()

    output_folder = OUTPUT_DIR / "cobertura_solo"
    output_folder.mkdir(parents=True, exist_ok=True)
    output_file = output_folder / f"cobertura_solo_{year}.tif"

    with open(output_file, "wb") as f:
        f.write(response.content)

    print(f"✅ Salvo: {output_file}")
    return output_file


# ============================================================
# 3. Temperatura da Superfície - MODIS LST (bônus)
# ============================================================

def download_lst(year=2025, month=1):
    """Temperatura da superfície (MODIS)."""
    print(f"\n🌡️  Baixando LST - {year}/{month:02d}...")

    start_date = f"{year}-{month:02d}-01"
    end_date = f"{year}-{month:02d}-28"

    lst = (ee.ImageCollection("MODIS/061/MOD11A2")
           .filterDate(start_date, end_date)
           .select("LST_Day_1km")
           .mean()
           .multiply(0.02)  # Converte para Kelvin
           .subtract(273.15)  # Converte para Celsius
           .clip(SAO_PAULO_MUNICIPIO))

    url = lst.getDownloadUrl({
        "scale": 1000,
        "region": SAO_PAULO_MUNICIPIO,
        "format": "GEO_TIFF",
        "crs": "EPSG:4326",
    })

    response = requests.get(url)
    response.raise_for_status()

    output_folder = OUTPUT_DIR / "temperatura"
    output_folder.mkdir(parents=True, exist_ok=True)
    output_file = output_folder / f"lst_media_{year}{month:02d}.tif"

    with open(output_file, "wb") as f:
        f.write(response.content)

    print(f"✅ Salvo: {output_file}")
    return output_file


# ============================================================
# Execução
# ============================================================

if __name__ == "__main__":
    print("=" * 60)
    print("📦 Download de dados geoespaciais para São Paulo")
    print("=" * 60)

    # Pluviosidade
    download_chirps_monthly(year=2025, month=3)

    # Uso e cobertura do solo
    download_mapbiomas_like(year=2023)

    # Temperatura (bônus - terceira camada!)
    download_lst(year=2025, month=3)

    print("\n" + "=" * 60)
    print("✅ Downloads concluídos!")
    print(f"📁 Pasta: {OUTPUT_DIR}/")
    print("=" * 60)
    print("\nPróximo passo: gerar arquivos .tab e executar o Racer:")
    print(f'  racer --input-dir "{OUTPUT_DIR}" --resolution 9 --window 5')
