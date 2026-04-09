# 🗺️ Racer

Sistema de geoprocessamento de alto desempenho para geração de database de pesquisa de propriedade em mapas. Construído em **Rust**, converte dados raster (GeoTIFF) em um banco de dados vetorial indexado por **Uber H3**, armazenado no formato **GeoPackage (.gpkg)**.

## 📸 Exemplo: São Paulo

Dados sintéticos gerados com `gen_sao_paulo.py` (pode ser regenerado por qualquer pessoa):

![São Paulo - Cobertura do Solo](docs/sp_destaque.png)

**Resultado do processamento:**
- 3 camadas (cobertura solo, pluviosidade, temperatura)
- 243.645 células H3 geradas em ~8 segundos
- Bitmask consolidado com presença + qualidade por camada

![Camadas combinadas](docs/sp_combined.png)

---

## 📋 Visão Geral

O Racer processa mapas no formato raster e os mapeia para uma grade hexagonal global (Uber H3). O objetivo principal é consolidar múltiplas fontes de dados espaciais (camadas) em um único arquivo GeoPackage, onde cada célula H3 contém um **bitmask** representando a presença e a qualidade da informação em cada camada.

### Casos de Uso

- Cobertura de sinal de telefonia (3G, 4G, 5G)
- Mapas de cobertura Indoor vs Outdoor
- Qualquer dado raster que precise ser consolidado em grade hexagonal

## ✨ Funcionalidades

- **Até 16 camadas simultâneas** com bitmask de 32 bits (2 bits por camada)
- **Classificação automática** Indoor/Outdoor baseada no nome do arquivo
- **Georreferenciamento preciso** via arquivos TAB (Transformação Afim OLS)
- **Unificação automática** — não é necessário unir arquivos previamente no QGIS
- **Modo diagnóstico** para debug de coordenadas específicas
- **Scripts Python** auxiliares para validação e geração de dados sintéticos

## 🚀 Instalação

### Pré-requisitos

- [Rust](https://www.rust-lang.org/tools/install) (edição 2024+)
- Cargo (gerenciador de pacotes Rust)

### Build

```bash
# Debug
cargo build

# Release (recomendado para produção)
cargo build --release
```

O binário será gerado em `target/release/racer.exe` (Windows) ou `target/release/racer` (Linux/macOS).

## 📖 Uso

### Comando Básico

```bash
racer --input-dir "caminho/para/mapas" --resolution 10 --window 7
```

### Parâmetros

| Parâmetro | Descrição | Obrigatório |
|-----------|-----------|:-----------:|
| `--input-dir` | Diretório raiz contendo subpastas de camadas | ✅ |
| `--resolution` | Resolução H3 (0-15) | ✅ |
| `--window` | Tamanho da janela de análise | ✅ |
| `--threshold` | Threshold de cobertura (padrão: 35%) | ❌ |
| `--indoor-threshold` | Threshold Indoor (padrão: 50%) | ❌ |
| `--output` | Arquivo de saída (padrão: `racer_db.gpkg`) | ❌ |
| `--diagnose` | H3 index para diagnóstico | ❌ |
| `--diagnose-point` | Lat,Lon para diagnóstico | ❌ |

### Exemplo

```bash
# Processar mapas do Rio de Janeiro
target\release\racer.exe --input-dir "Rio" --resolution 10 --window 7

# Com diagnóstico de um hexágono específico
target\release\racer.exe --input-dir "Rio" --resolution 10 --window 7 --diagnose "8aa891610a1ffff"
```

## 📁 Estrutura de Entrada

O sistema espera uma estrutura de diretórios organizada por camadas:

```
input-dir/
├── 3g/
│   ├── M_IND_3G_*.tif      # Raster INDOOR
│   ├── M_IND_3G_*.tab      # Georreferenciamento
│   ├── M_OUT_3G_*.tif      # Raster OUTDOOR
│   └── M_OUT_3G_*.tab
├── 4g/
│   ├── M_IND_4G_*.tif
│   ├── M_IND_4G_*.tab
│   ├── M_OUT_4G_*.tif
│   └── M_OUT_4G_*.tab
└── 5g/
    ├── M_IND_5G_*.tif
    ├── M_IND_5G_*.tab
    ├── M_OUT_5G_*.tif
    └── M_OUT_5G_*.tab
```

### Formatos de Arquivo

| Formato | Extensão | Obrigatório | Finalidade |
|---------|----------|:-----------:|------------|
| **GeoTIFF** | `.tif` / `.tiff` | ✅ | Dados raster de cobertura |
| **TAB (MapInfo)** | `.tab` | ✅ | Georreferenciamento via pontos de controle |
| **GeoPackage** | `.gpkg` | — | Banco de dados de saída (gerado) |

### Classificação de Arquivos

- Arquivos com **"IND"** no nome → **Indoor**
- Demais arquivos → **Outdoor**

## 🔧 Como Funciona

### 1. Mapeamento de Camadas
Cada subpasta recebe um **ID de Camada** (0 a 15).

### 2. Rasterização em Memória
Para cada hexágono H3, o sistema calcula estatísticas de cobertura.

### 3. Bitmask por Camada
Cada camada usa **2 bits** no `data_value`:

| Bit | Nome | Condição |
|-----|------|----------|
| 0 | **Presença** | Cobertura ≥ 35% dos pixels ativos |
| 1 | **Qualidade** | > 50% dos pixels ativos são Indoor |

### 4. Valores de Pixel

| Valor | Significado |
|-------|-------------|
| `254` | Cobertura plena |
| `0` | Cobertura parcial |
| `255` | Fundo (ignorado) |

### 5. Saída GeoPackage
Gera tabela `racer_cells` com:
- `h3_index`: Índice H3 em hexadecimal
- `geom`: Geometria WKB (WGS 84)
- `data_value`: Bitmask consolidado (32 bits)

### 6. Legenda
Arquivo `legend_h3.txt` gerado automaticamente — dicionário para interpretar o `data_value`.

## 🐍 Scripts Python Auxiliares

| Script | Finalidade |
|--------|-----------|
| `gen_synthetic.py` | Gera TIFF sintético 200×200 para testes |
| `validate_synthetic.py` | Valida células GPKG contra TIFF original |
| `h3_neighbors.py` | Converte Lat/Lon para H3 e lista vizinhos (k-ring) |
| `export_gpkg.py` | Exporta SQLite para GeoPackage com filtragem |

### Gerar Dados de Teste

```bash
python gen_synthetic.py
python validate_synthetic.py
```

## 🔍 Diagnóstico

### Modo Diagnose por H3

```bash
racer --input-dir "Rio" --resolution 10 --diagnose "8aa891610a1ffff"
```

### Modo Diagnose por Coordenada

```bash
racer --input-dir "Rio" --resolution 10 --diagnose-point "-22.9068,-43.1729"
```

## 📊 Exemplo de Saída

Após o processamento, o arquivo `racer_db.gpkg` conterá:

```
h3_index        | data_value | geom
----------------|------------|------
8aa891610a1ffff | 5          | <WKB Polygon>
8aa891610a3ffff | 3          | <WKB Polygon>
...
```

**Interpretação do `data_value`** (exemplo com 3 camadas):
- `5` = binário `101` → Camada 0: Presença ✅, Camada 1: Presença + Qualidade ✅✅, Camada 2: Ausente ❌

Consulte `legend_h3.txt` para mapeamento completo.

## 🏗️ Arquitetura

```
src/
├── main.rs           # CLI, fluxo principal, diagnóstico
├── db.rs             # Gerenciamento do banco GeoPackage
├── h3_gen.rs         # Geração de células H3, WKB
└── raster/
    ├── mod.rs        # Módulo raster
    ├── geotiff.rs    # Leitura de GeoTIFF
    └── tab.rs        # Parser de arquivos TAB
```

## 📦 Dependências

| Crate | Versão | Uso |
|-------|--------|-----|
| `h3o` | 0.9.4 | Indexação Uber H3 |
| `tiff` | 0.10.3 | Leitura de GeoTIFF |
| `rusqlite` | 0.37.0 | Banco SQLite/GeoPackage |
| `geo` / `geo-types` | — | Geometrias espaciais |
| `clap` | — | Parsing de argumentos CLI |
| `regex` | — | Parser de arquivos TAB |
| `walkdir` | — | Escaneamento recursivo |

## 🗂️ Notas sobre Dados de Mapa

> ⚠️ **Atenção**: Os arquivos de mapa (pastas `Rio/`, `test_synthetic/`, arquivos `.tif`, `.tab`, `.gpkg`) são **dados do cliente** e estão incluídos no `.gitignore`. Não serão versionados no Git.
>
> Para compartilhá-los, utilize:
> - **Google Cloud Storage Bucket**
> - **Google Drive** / **OneDrive**
> - Outro serviço de armazenamento de arquivos grandes

## 📝 Documentação Adicional

- [Funcionalidades.md](./Funcionalidades.md) — Documentação detalhada V3.1
- [How To Use.md](./How%20To%20Use.md) — Exemplo de linha de comando

## 📄 Licença

Proprietário. Todos os direitos reservados.

---

**Versão**: V3.1  
**Linguagem**: Rust 2024  
**Indexação**: Uber H3 (Resoluções 0-15)
