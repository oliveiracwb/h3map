# Documentação de Funcionalidades - Projeto Racer (V3.1)

Esta documentação detalha o funcionamento, fluxos e funcionalidades do sistema **Racer**, uma ferramenta de geoprocessamento de alto desempenho focada na conversão de dados raster para um banco de dados vetorial indexado por H3.

## 1. Visão Geral
O Racer processa mapas no formato raster (GeoTIFF) e os mapeia para uma grade hexagonal global (Uber H3). O objetivo principal é consolidar múltiplas fontes de dados espaciais (camadas) em um único arquivo **GeoPackage (.gpkg)**, onde cada célula H3 contém um bitmask representando a presença e a qualidade da informação em cada camada.

## 2. Estrutura de Entrada
O sistema opera sobre uma estrutura de diretórios organizada por camadas:
- **Diretório Raiz**: Contém subpastas. Cada subpasta representa uma **Camada (Layer)**.
- **Arquivos GeoTIFF (.tif/.tiff)**: Contêm os dados geoespaciais (pixels).
- **Arquivos TAB (.tab)**: **Obrigatório** para o georreferenciamento. O Racer usa os pontos de controle do arquivo TAB para mapear pixels em coordenadas geográficas via Transformação Afim (Mínimos Quadrados).
- **Unificação Automática**: **Não é necessário unir os arquivos previamente** no QGIS ou outra ferramenta. O Racer processa todos os arquivos de uma pasta (camada) e consolida os sinais de cobertura diretamente em memória para cada célula H3.

## 3. Fluxo de Funcionamento (Step-by-Step)

### Passo 1: Mapeamento de Camadas
Ao iniciar, o Racer escaneia o diretório de entrada:
1. Identifica as subpastas e atribui a cada uma um **ID de Camada** (0 a 15).
2. O sistema suporta até **16 camadas simultâneas** dentro de um bitmask de 32 bits.

### Passo 2: Classificação de Sinal (Indoor vs Outdoor)
O sistema diferencia o tipo de ambiente baseado no nome dos arquivos:
- Arquivos que possuem **"IND"** no nome são tratados como sinais **INDOOR**.
- Demais arquivos são tratados como sinais **OUTDOOR**.

### Passo 3: Processamento Raster (Rasterização em Memória)
Para cada camada, o Racer processa todos os arquivos TIFF nela contidos:
1. Carrega os dados raster em memória.
2. Identifica todos os hexágonos H3 (na resolução especificada) que intersectam a área do mapa.
3. Para cada hexágono, realiza um scan dos pixels internos para calcular estatísticas de cobertura.

### Passo 4: Lógica de Atributos e Bitmask
O Racer utiliza um bitmask de 2 bits por camada para definir o estado de cada célula H3:
- **Bit de Presença (Bit 0 da Camada)**: Define se há sinal suficiente.
- **Bit de Qualidade (Bit 1 da Camada)**: Define se o sinal é predominantemente Indoor.

#### Critérios de Decisão (Modo Threshold):
- **Cobertura**: Se a proporção de pixels ativos (valores 0 ou 254) em relação à área total do hexágono for $\ge 35\%$ (configurável), a **Presença** é marcada.
- **Dominância Indoor**: Se a Presença for confirmada e $> 50\%$ desses pixels ativos vierem de arquivos classificados como "IND", a **Qualidade** (Plena) é marcada.

### Passo 5: Geração do Banco de Dados (GeoPackage)
Os dados consolidados são gravados em um arquivo SQLite compatível com o padrão GeoPackage:
- **Tabela `racer_cells`**:
    - `h3_index`: Índice H3 em formato hexadecimal.
    - `geom`: Geometria do hexágono (Polygon) em WKB (WGS 84).
    - `data_value`: Valor inteiro de 32 bits (o bitmask consolidado de todas as camadas).

### Passo 6: Documentação de Legenda
O sistema gera automaticamente um arquivo `legend_h3.txt` que serve como "dicionário" para interpretar o `data_value`. Ele associa o nome da pasta (ex: "Sinal_5G") aos bits específicos no banco de dados.

---

## 4. Funcionalidades de Suporte

### Diagnóstico (Modo Debug)
O Racer possui um modo de diagnóstico que permite inspecionar uma coordenada ou hexágono específico:
- Mostra quais arquivos raster cobrem aquele ponto.
- Exibe um "dump" dos pixels ao redor do centroide.
- Detalha o cálculo exato que levou à aceitação ou rejeição daquela célula.

### Geração de Dados Sintéticos
Inclui scripts Python (`gen_synthetic.py`) para gerar mapas de teste com geometrias conhecidas e georreferenciamento rotacionado, permitindo validar a precisão da ferramenta de rasterização.

---

## 5. Resumo Técnico
- **Linguagem**: Rust (Core), Python (Scripts auxiliares).
- **Indexação**: Uber H3 (Resoluções 0 a 15).
- **Formatos**: Entrada (GeoTIFF + TAB), Saída (GeoPackage/SQLite).
- **Capacidade**: Até 16 camadas independentes com atributos de presença e qualidade.
