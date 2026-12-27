"""Sementes inventadas para o fuzzing: `python fuzz/sementes.py PASTA` cria uma pasta por alvo. Nada vem de música real."""
import os
import struct
import sys

raiz = sys.argv[1]


def grava(alvo, nome, b):
    os.makedirs(os.path.join(raiz, alvo), exist_ok=True)
    with open(os.path.join(raiz, alvo, nome), "wb") as f:
        f.write(b if isinstance(b, bytes) else b.encode("utf8"))


# ── letras
LRC = "[ar:Banda]\n[offset:+250]\n[00:01.00]um dois\n[00:02.50][00:09.00]três\n"
YAML = "version: '1.0'\nmetadata:\n  title: T\n  duration_ms: 20000\nlines:\n- text: um dois\n  start_ms: 1000\n  end_ms: 2000\n  words:\n  - text: 'um '\n    start_ms: 1000\n  - text: dois\n    start_ms: 1500\n"
grava("letras", "simples", LRC)
grava("letras", "rico", "[00:01.00]<00:01.00>um <00:01.50>dois <00:02.00>\n[01:02:03.004]três\n")
grava("letras", "ttml", '<tt xmlns="x"><body><div><p begin="1.0s" end="2.0s"><span begin="1.0s">um</span> <span begin="00:01.5">dois &amp; &#39;</span></p><p begin="1500ms">três</p><!-- c --></div></body></tt>')
grava("letras", "texto", "\num dois\n\ntrês\n")
grava("letras", "yaml", YAML)
grava("letras", "registro", "[00:01.00]Um dois\n\n\n" + YAML)

# ── playlists: o primeiro byte é o formato
grava("playlists", "m3u", "\0#EXTM3U\n#PLAYLIST:Lista\n#EXTINF:12.5 x=1,Banda - Um\na.flac\nfile:///D:/m/a%20b.flac\n")
grava("playlists", "xspf", "\1<playlist><title>L</title><trackList><track><location>file:///D:/a.flac</location><title>Um &amp; dois</title><creator>Banda</creator><duration>1000</duration></track></trackList></playlist>")
grava("playlists", "csv", '\2titulo,artista,album,caminho,duracao_s\n"Um, ""dois""",Banda,Disco,a.flac,12\n')
grava("playlists", "json", '\3{"nome":"L","faixas":[{"caminho":"a.flac","titulo":"Um","artista":"Banda","album":"","duracao_ms":1}]}')
grava("playlists", "txt", "\4Banda - Um (ao vivo)\nDois\n")

# ── etiquetas: o primeiro byte é a extensão
u32le, u32be = (lambda n: struct.pack("<I", n)), (lambda n: struct.pack(">I", n))


def comentario(marca=b""):
    v = [b"TITLE=Um", b"ARTIST=Banda", b"TRACKNUMBER=1/2", b"ISRC=XXXXX0000001"]
    return marca + u32le(4) + b"teste"[:4] + u32le(len(v)) + b"".join(u32le(len(x)) + x for x in v)


def bloco(tipo, corpo, fim=False):
    return bytes([tipo | (128 if fim else 0)]) + u32be(len(corpo))[1:] + corpo


INFO = struct.pack(">HH", 4096, 4096) + b"\0" * 6 + ((44100 << 44) | (1 << 41) | (15 << 36) | 44100).to_bytes(8, "big") + b"\0" * 16
FOTO = u32be(3) + u32be(9) + b"image/png" + u32be(0) + u32be(1) * 2 + u32be(24) + u32be(0) + u32be(8) + b"\x89PNG\r\n\x1a\n"
grava("etiquetas", "flac", b"\0fLaC" + bloco(0, INFO) + bloco(4, comentario()) + bloco(6, FOTO) + bloco(1, b"\0" * 8, True) + b"\xff\xf8" + b"\0" * 32)


def quadro(nome, corpo):
    return nome + bytes([0, 0, 0, len(corpo)]) + b"\0\0" + corpo


ID3 = quadro(b"TIT2", b"\3Um") + quadro(b"TPE1", b"\1\xff\xfeB\0a\0") + quadro(b"APIC", b"\0image/png\0\3\0\x89PNG") + quadro(b"TRCK", b"\0001/2")
MP3 = (b"\xff\xfb\x90\x00" + b"\0" * 413) * 3
grava("etiquetas", "mp3", b"\1ID3\4\0\0" + bytes([0, 0, 0, len(ID3)]) + ID3 + MP3)
grava("etiquetas", "mp3v1", b"\1" + MP3 + b"TAG" + b"Um".ljust(30, b"\0") + b"Banda".ljust(30, b"\0") + b"\0" * 65)


def caixa(nome, *corpo):
    c = b"".join(corpo)
    return u32be(8 + len(c)) + nome + c


ILST = caixa(b"ilst", caixa(b"\xa9nam", caixa(b"data", u32be(1), u32be(0), b"Um")), caixa(b"trkn", caixa(b"data", u32be(0) * 2, b"\0\0\0\1\0\2\0\0")))
MDHD = caixa(b"mdhd", u32be(0) * 3, u32be(44100), u32be(44100), u32be(0))
STSD = caixa(b"stsd", u32be(0), u32be(1), caixa(b"mp4a", b"\0" * 6 + b"\0\1" + b"\0" * 8 + b"\0\2\0\x10\0\0\0\0" + u32be(44100 << 16), caixa(b"esds", u32be(0), b"\3\x19\0\0\0\4\x11\x40\x15\0\0\0" + u32be(128000) * 2 + b"\5\2\x12\x10")))
TRAK = caixa(b"trak", caixa(b"mdia", MDHD, caixa(b"hdlr", u32be(0) * 2, b"soun", b"\0" * 13), caixa(b"minf", caixa(b"stbl", STSD))))
grava("etiquetas", "m4a", b"\2" + caixa(b"ftyp", b"M4A \0\0\0\0M4A ") + caixa(b"moov", TRAK, caixa(b"udta", caixa(b"meta", u32be(0), caixa(b"hdlr", u32be(0) * 2, b"mdirappl", b"\0" * 9), ILST))) + caixa(b"mdat", b"\0" * 16))


def crc(b):
    c = 0
    for x in b:
        c ^= x << 24
        for _ in range(8):
            c = ((c << 1) ^ 0x04C11DB7 if c & 0x80000000 else c << 1) & 0xFFFFFFFF
    return c


def pagina(corpo, marcas, granulo, seq):
    n = len(corpo)
    seg = b"\xff" * (n // 255) + bytes([n % 255])
    cab = b"OggS\0" + bytes([marcas]) + struct.pack("<qII", granulo, 7, seq)
    return cab + u32le(crc(cab + u32le(0) + bytes([len(seg)]) + seg + corpo)) + bytes([len(seg)]) + seg + corpo


CABECA = b"OpusHead\1\2" + struct.pack("<HIhB", 312, 48000, 0, 0)
OPUS = pagina(CABECA, 2, 0, 0) + pagina(comentario(b"OpusTags"), 0, 0, 1) + pagina(b"\xfc\xff\xfe", 4, 960, 2)
grava("etiquetas", "opus", b"\4" + OPUS)
VORBIS = b"\1vorbis" + u32le(0) + b"\2" + u32le(44100) + u32le(0) * 3 + b"\xb8\1"
grava("etiquetas", "ogg", b"\3" + pagina(VORBIS, 2, 0, 0) + pagina(comentario(b"\3vorbis") + b"\1", 0, 0, 1) + pagina(b"\5vorbis" + b"\0" * 20, 4, 44100, 2))
FMT = struct.pack("<HHIIHH", 1, 2, 44100, 176400, 4, 16)
LISTA = b"INFO" + b"INAM" + u32le(2) + b"Um" + b"IART" + u32le(6) + b"Banda\0"
RIFF = b"WAVE" + b"fmt " + u32le(16) + FMT + b"LIST" + u32le(len(LISTA)) + LISTA + b"id3 " + u32le(10 + len(ID3)) + b"ID3\4\0\0" + bytes([0, 0, 0, len(ID3)]) + ID3 + b"data" + u32le(16) + b"\0" * 16
grava("etiquetas", "wav", b"\5RIFF" + u32le(len(RIFF)) + RIFF)
COMM = struct.pack(">HIH", 2, 4, 16) + b"\x40\x0e\xac\x44" + b"\0" * 6
AIFF = b"AIFF" + b"COMM" + u32be(18) + COMM + b"NAME" + u32be(2) + b"Um" + b"SSND" + u32be(24) + b"\0" * 24
grava("etiquetas", "aiff", b"\6FORM" + u32be(len(AIFF)) + AIFF)
grava("etiquetas", "aac", b"\7" + (b"\xff\xf1\x50\x80\x02\x1f\xfc" + b"\0" * 9) * 4)

# ── o que o app lê byte a byte
grava("ogg_cue", "comentario", comentario(b"OpusTags"))
grava("ogg_cue", "paginas", OPUS)
grava("ogg_cue", "cue", 'REM DATE 1999\nPERFORMER "Banda"\nTITLE "Disco"\nFILE "x.wav" WAVE\n  TRACK 01 AUDIO\n    TITLE "Um"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    INDEX 01 03:02:74\n')
