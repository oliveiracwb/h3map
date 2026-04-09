"""
Gera imagens de visualização das camadas de São Paulo para o README.
"""
import numpy as np
from PIL import Image
import rasterio

def load_tiff(path):
    with rasterio.open(path) as ds:
        return ds.read(1)

# Carregar dados
print("Carregando dados...")
pluv = load_tiff('sp_exemplo/pluviosidade/pluv_acumulado_202503.tif')
cob = load_tiff('sp_exemplo/cobertura_solo/cobertura_solo_2023.tif')
temp = load_tiff('sp_exemplo/temperatura/lst_media_202503.tif')

print(f"Pluviosidade: shape={pluv.shape}, unicos={np.unique(pluv)}")
print(f"Cobertura:    shape={cob.shape}, unicos={np.unique(cob)}")
print(f"Temperatura:  shape={temp.shape}, unicos={np.unique(temp)}")

# ============================================================
# 1. Pluviosidade - mapa de calor azul
# ============================================================
print("\nGerando imagem de pluviosidade...")
pluv_color = np.zeros((pluv.shape[0], pluv.shape[1], 3), dtype=np.uint8)

# 255 = fundo (branco), 0 = parcial (azul claro), 254 = pleno (azul escuro)
mask_fundo = (pluv == 255)
mask_parcial = (pluv == 0)
mask_pleno = (pluv == 254)

# Fundo: branco
pluv_color[mask_fundo] = [240, 240, 245]

# Parcial: azul claro
pluv_color[mask_parcial] = [135, 206, 250]

# Pleno: azul escuro
pluv_color[mask_pleno] = [30, 60, 180]

img_pluv = Image.fromarray(pluv_color)
img_pluv.save('docs/sp_pluviosidade.png')
print("  ✅ docs/sp_pluviosidade.png")

# ============================================================
# 2. Cobertura do Solo - mapa temático
# ============================================================
print("Gerando imagem de cobertura do solo...")
cob_color = np.zeros((cob.shape[0], cob.shape[1], 3), dtype=np.uint8)

mask_fundo = (cob == 255)
mask_parcial = (cob == 0)
mask_pleno = (cob == 254)

# Fundo: branco
cob_color[mask_fundo] = [240, 240, 245]

# Parcial: amarelo
cob_color[mask_parcial] = [255, 220, 100]

# Pleno: verde (vegetação/urbano)
cob_color[mask_pleno] = [50, 160, 60]

img_cob = Image.fromarray(cob_color)
img_cob.save('docs/sp_cobertura_solo.png')
print("  ✅ docs/sp_cobertura_solo.png")

# ============================================================
# 3. Temperatura - mapa de calor vermelho
# ============================================================
print("Gerando imagem de temperatura...")
temp_color = np.zeros((temp.shape[0], temp.shape[1], 3), dtype=np.uint8)

mask_fundo = (temp == 255)
mask_parcial = (temp == 0)
mask_pleno = (temp == 254)

# Fundo: branco
temp_color[mask_fundo] = [240, 240, 245]

# Parcial: laranja
temp_color[mask_parcial] = [255, 165, 0]

# Pleno: vermelho (ilha de calor)
temp_color[mask_pleno] = [200, 30, 30]

img_temp = Image.fromarray(temp_color)
img_temp.save('docs/sp_temperatura.png')
print("  ✅ docs/sp_temperatura.png")

# ============================================================
# 4. Imagem combinada (3 camadas lado a lado)
# ============================================================
print("Gerando imagem combinada...")
combined = Image.new('RGB', (pluv.shape[1] * 3 + 40, pluv.shape[0] + 80), (255, 255, 255))

# Adicionar título
from PIL import ImageDraw, ImageFont
draw = ImageDraw.Draw(combined)

try:
    font = ImageFont.truetype("arial.ttf", 20)
except:
    font = ImageFont.load_default()

# Posicionar imagens
offset_x = 10
for img, title in [(img_pluv, "Pluviosidade"), (img_cob, "Cobertura do Solo"), (img_temp, "Temperatura")]:
    combined.paste(img, (offset_x, 40))
    draw.text((offset_x + img.width // 2 - len(title) * 5, 10), title, fill=(50, 50, 50), font=font)
    offset_x += img.width + 10

combined.save('docs/sp_combined.png')
print("  ✅ docs/sp_combined.png")

# ============================================================
# 5. Imagem de destaque (cobertura do solo - mais bonita)
# ============================================================
print("Gerando imagem de destaque...")

# Criar versão mais elaborada com borda e legenda
w, h = cob.shape[1], cob.shape[0]
border = 60
legend_h = 80
final = Image.new('RGB', (w + border * 2, h + border + legend_h), (255, 255, 255))
final.paste(img_cob, (border, border))

draw = ImageDraw.Draw(final)

try:
    font_title = ImageFont.truetype("arial.ttf", 24)
    font_legend = ImageFont.truetype("arial.ttf", 16)
except:
    font_title = ImageFont.load_default()
    font_legend = ImageFont.load_default()

# Título
title = "São Paulo - Cobertura do Solo"
draw.text((w // 2 - len(title) * 6, 15), title, fill=(30, 30, 30), font=font_title)

# Legenda
legend_y = h + border + 10
items = [
    ("■", [50, 160, 60], "Pleno"),
    ("■", [255, 220, 100], "Parcial"),
    ("■", [240, 240, 245], "Sem dados"),
]

x_pos = border
for square, color, label in items:
    draw.rectangle([x_pos, legend_y, x_pos + 20, legend_y + 20], fill=tuple(color), outline=(150, 150, 150))
    draw.text((x_pos + 25, legend_y), label, fill=(50, 50, 50), font=font_legend)
    x_pos += 100

final.save('docs/sp_destaque.png')
print("  ✅ docs/sp_destaque.png")

print("\n✅ Todas as imagens geradas com sucesso!")
