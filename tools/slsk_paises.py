"""Converte o banco IP -> país do Nicotine+ (IP2Location LITE, CC BY-SA 4.0) para o formato
compacto do Audiophile: zlib de [u32 n][n x u32 LE limites superiores][n x 2 bytes do país].

Uso: python -I tools/slsk_paises.py CAMINHO/ip_country_data.csv crates/slsk-client/dados/ip_pais.bin
"""
import struct
import sys
import zlib

entrada, saida = sys.argv[1], sys.argv[2]
linhas = [l.strip() for l in open(entrada, encoding="utf-8") if l.strip() and not l.startswith("#")]
limites = [int(x) for x in linhas[0].split(",")]
paises = linhas[1].split(",")
assert len(limites) == len(paises), (len(limites), len(paises))
assert limites == sorted(limites)
corpo = struct.pack("<I", len(limites)) + struct.pack(f"<{len(limites)}I", *limites)
corpo += b"".join((p if p else "--").encode("ascii")[:2].ljust(2, b"-") for p in paises)
open(saida, "wb").write(zlib.compress(corpo, 9))
print(len(limites), "faixas,", len(zlib.compress(corpo, 9)), "bytes")
