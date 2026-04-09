"""
Gera dados sintéticos realistas da cidade de São Paulo para demonstração do Racer.

Camadas geradas (formato Racer: 0=parcial, 254=pleno, 255=fundo):
  1. Pluviosidade (precipitação mensal simulada)
  2. Cobertura do Solo (urbano, vegetação, água)
  3. Temperatura de Superfície (simulada)

Saída: pasta "sp_exemplo/" com GeoTIFFs + arquivos TAB prontos para o Racer.

Uso:
  python gen_sao_paulo.py
  racer --input-dir sp_exemplo --resolution 10 --window 5
"""

import struct
import math
import os
from pathlib import Path

import rasterio
from rasterio.transform import from_bounds
from rasterio.crs import CRS


# ============================================================
# Configuração
# ============================================================

# Limites de São Paulo (aproximados)
LON_MIN, LON_MAX = -46.82, -46.35
LAT_MIN, LAT_MAX = -24.05, -23.35

WIDTH = 500   # pixels (resolução ~100m por pixel)
HEIGHT = 750  # pixels

OUTPUT_DIR = Path("sp_exemplo")

# Valores do Racer
COBERTURA_PARCIAL = 0
COBERTURA_PLENA = 254
FUNDO = 255


# ============================================================
# Funções auxiliares
# ============================================================

def criar_geotiff(caminho: str, dados, dtype="uint8"):
    """Salva um numpy array como GeoTIFF com CRS correto."""
    import numpy as np

    transform = from_bounds(LON_MIN, LAT_MIN, LON_MAX, LAT_MAX, WIDTH, HEIGHT)

    with rasterio.open(
        caminho,
        "w",
        driver="GTiff",
        height=HEIGHT,
        width=WIDTH,
        count=1,
        dtype=dtype,
        crs=CRS.from_epsg(4326),
        transform=transform,
    ) as dst:
        dst.write(np.array(dados, dtype=dtype), 1)

    print(f"  ✅ {caminho}")


def criar_tab(caminho_tab: str):
    """Gera arquivo TAB no formato MapInfo (ordem: geo primeiro, pixel depois)."""
    lon_min, lon_max = LON_MIN, LON_MAX
    lat_min, lat_max = LAT_MIN, LAT_MAX

    # Sem espaços após vírgulas (regex do tab.rs exige assim)
    content = f"""!table
!version 300
!charset WindowsLatin1

Definition Table
  File "{os.path.basename(caminho_tab).replace('.tab', '.tif')}"
  Type "RASTER"
  ({lon_min},{lat_max}) (0,0) Label "Pt 1",
  ({lon_max},{lat_max}) ({WIDTH},0) Label "Pt 2",
  ({lon_max},{lat_min}) ({WIDTH},{HEIGHT}) Label "Pt 3",
  ({lon_min},{lat_min}) (0,{HEIGHT}) Label "Pt 4"
  CoordSys Earth Projection 1, 104
  Units "degree"
"""

    with open(caminho_tab, "w", encoding="windows-1252") as f:
        f.write(content)

    print(f"  📋 {caminho_tab}")


def distancia_centro(r, c):
    """Distância normalizada do centro (0 a 1)."""
    cx, cy = WIDTH / 2, HEIGHT / 2
    max_dist = math.sqrt(cx ** 2 + cy ** 2)
    return math.sqrt((r - cx) ** 2 + (c - cy) ** 2) / max_dist


def noise_simples(r, c, seed=0):
    """Ruído pseudoaleatório simples."""
    import hashlib
    h = hashlib.md5(f"{seed}-{r}-{c}".encode()).digest()
    return struct.unpack("B", h[:1])[0] / 255.0


# ============================================================
# 1. Pluviosidade - simulando orografia de SP
# ============================================================

def gerar_pluviosidade():
    """
    Simula precipitação mensal em São Paulo.
    - Serra da Cantareira (norte): mais chuva → 254 (pleno)
    - Centro: menos chuva → 0 (parcial)
    - Sem cobertura: 255 (fundo)
    """
    import numpy as np

    print("🌧️  Gerando pluviosidade...")

    dados = np.full((HEIGHT, WIDTH), FUNDO, dtype=np.uint8)

    for r in range(HEIGHT):
        for c in range(WIDTH):
            d = distancia_centro(c, r)
            lat = LAT_MAX - (r / HEIGHT) * (LAT_MAX - LAT_MIN)

            # Base: probabilidade de chuva
            base_prob = 0.5

            # Norte (Cantareira): +40% chance
            norte_boost = max(0, (-lat - 23.6) * 2)

            # Centro: -30% (ilha de calor, menos chuva)
            urban_effect = -0.3 * math.exp(-d ** 2 * 8)

            # Ruído
            noise = (noise_simples(r, c, seed=42) - 0.5) * 0.4

            prob = base_prob + norte_boost + urban_effect + noise

            # Threshold para pleno/parcial
            if prob > 0.55:
                dados[r, c] = COBERTURA_PLENA  # 254
            elif prob > 0.35:
                dados[r, c] = COBERTURA_PARCIAL  # 0
            # else: FUNDO (255)

    output_folder = OUTPUT_DIR / "pluviosidade"
    output_folder.mkdir(parents=True, exist_ok=True)

    tif_path = output_folder / "pluv_acumulado_202503.tif"
    criar_geotiff(str(tif_path), dados, dtype="uint8")
    criar_tab(str(output_folder / "pluv_acumulado_202503.tab"))

    # Estatísticas
    plena = np.sum(dados == 254)
    parcial = np.sum(dados == 0)
    fundo = np.sum(dados == 255)
    print(f"     📊 Pleno: {plena:,} | Parcial: {parcial:,} | Fundo: {fundo:,}")

    return dados


# ============================================================
# 2. Cobertura do Solo - classes categóricas
# ============================================================

def gerar_cobertura_solo():
    """
    Simula uso do solo:
      - Área urbana → 254 (pleno)
      - Vegetação/água → 254 (pleno)
      - Sem dados → 255 (fundo)
    """
    import numpy as np

    print("🗺️  Gerando cobertura do solo...")

    dados = np.full((HEIGHT, WIDTH), FUNDO, dtype=np.uint8)

    for r in range(HEIGHT):
        for c in range(WIDTH):
            lat = LAT_MAX - (r / HEIGHT) * (LAT_MAX - LAT_MIN)
            lon = LON_MIN + (c / WIDTH) * (LON_MAX - LON_MIN)
            d = distancia_centro(c, r)

            # Tem cobertura na maior parte de SP
            tem_dados = False

            # Centro: urbano (raio ~8km)
            if d < 0.25:
                tem_dados = True
            # Zona Sul: vegetação
            elif lat < -23.75:
                tem_dados = noise_simples(r, c, seed=10) > 0.2
            # Norte (Cantareira): floresta
            elif lat > -23.55:
                tem_dados = noise_simples(r, c, seed=20) > 0.25
            # Leste/Zona Leste: agricultura/pastagem
            elif lon > -46.55:
                tem_dados = noise_simples(r, c, seed=40) > 0.3
            # Oeste: misto
            else:
                tem_dados = noise_simples(r, c, seed=50) > 0.35

            if tem_dados:
                # Urbano no centro, vegetação fora
                if d < 0.18:
                    dados[r, c] = COBERTURA_PLENA  # Urbano
                else:
                    # Mistura: 80% pleno, 20% parcial
                    if noise_simples(r, c, seed=99) > 0.2:
                        dados[r, c] = COBERTURA_PLENA
                    else:
                        dados[r, c] = COBERTURA_PARCIAL

    output_folder = OUTPUT_DIR / "cobertura_solo"
    output_folder.mkdir(parents=True, exist_ok=True)

    tif_path = output_folder / "cobertura_solo_2023.tif"
    criar_geotiff(str(tif_path), dados, dtype="uint8")
    criar_tab(str(output_folder / "cobertura_solo_2023.tab"))

    # Estatísticas
    plena = np.sum(dados == 254)
    parcial = np.sum(dados == 0)
    fundo = np.sum(dados == 255)
    print(f"     📊 Pleno: {plena:,} | Parcial: {parcial:,} | Fundo: {fundo:,}")

    return dados


# ============================================================
# 3. Temperatura de Superfície - ilha de calor
# ============================================================

def gerar_temperatura():
    """
    Simula temperatura de superfície.
    - Centro quente → 254 (pleno)
    - Periferia mais fria → 0 (parcial)
    - Áreas verdes → 255 (fundo, não medido)
    """
    import numpy as np

    print("🌡️  Gerando temperatura...")

    dados = np.full((HEIGHT, WIDTH), FUNDO, dtype=np.uint8)

    for r in range(HEIGHT):
        for c in range(WIDTH):
            lat = LAT_MAX - (r / HEIGHT) * (LAT_MAX - LAT_MIN)
            d = distancia_centro(c, r)

            # Base: probabilidade de medição
            # Centro: sempre medido
            prob_medicao = 0.9 * math.exp(-d ** 2 * 5)

            # Norte (vegetação): menos medições
            if lat > -23.55:
                prob_medicao *= 0.5

            # Ruído
            noise = (noise_simples(r, c, seed=77) - 0.5) * 0.2
            prob_medicao += noise

            if prob_medicao > 0.3:
                # Dentro da área medida: quente ou frio?
                if d < 0.15:
                    # Centro: quente
                    dados[r, c] = COBERTURA_PLENA  # 254
                elif prob_medicao > 0.5:
                    dados[r, c] = COBERTURA_PLENA
                else:
                    dados[r, c] = COBERTURA_PARCIAL  # 0

    output_folder = OUTPUT_DIR / "temperatura"
    output_folder.mkdir(parents=True, exist_ok=True)

    tif_path = output_folder / "lst_media_202503.tif"
    criar_geotiff(str(tif_path), dados, dtype="uint8")
    criar_tab(str(output_folder / "lst_media_202503.tab"))

    # Estatísticas
    plena = np.sum(dados == 254)
    parcial = np.sum(dados == 0)
    fundo = np.sum(dados == 255)
    print(f"     📊 Pleno: {plena:,} | Parcial: {parcial:,} | Fundo: {fundo:,}")

    return dados


# ============================================================
# Execução
# ============================================================

if __name__ == "__main__":
    print("=" * 60)
    print("🏙️  Gerando dados sintéticos - São Paulo")
    print("=" * 60)
    print()

    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)

    gerar_pluviosidade()
    gerar_cobertura_solo()
    gerar_temperatura()

    print()
    print("=" * 60)
    print("✅ Dados gerados com sucesso!")
    print(f"📁 Pasta: {OUTPUT_DIR}/")
    print("=" * 60)
    print()
    print("Estrutura gerada:")
    for f in sorted(OUTPUT_DIR.rglob("*")):
        size = f.stat().st_size if f.is_file() else 0
        prefix = "   " + "└── " if f.is_file() else "   "
        print(f"{prefix}{f.relative_to(OUTPUT_DIR)} ({size:,} bytes)")

    print()
    print("Próximo passo: executar o Racer")
    print(f'  racer --input-dir "{OUTPUT_DIR}" --resolution 10 --window 5')
    print()
