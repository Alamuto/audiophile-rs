"""Gera a matriz de paridade (fase R0) a partir do código dos cinco apps atuais.

Uma linha por configuração ou funcionalidade, com ID estável, origem, fase de destino e estado.
Rodar de novo atualiza a matriz sem perder o estado já marcado (lido de `docs/paridade.csv`).

uso: python tools/paridade.py [raiz_do_projeto_audiofilo]
     python tools/paridade.py --conferir   # portão do aceite (R9.3): não grava nada; sai com 1 se algo falhar
"""
from __future__ import annotations

import argparse
import ast
import csv
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
DEFAULT_ROOT = HERE.parent

# Fases do plano (PLANO_RECONSTRUCAO.md, seção 10)
PHASES = {"R1": "Núcleo", "R2": "Player", "R3": "Soulseek", "R3s": "Soulseek social", "R4": "Esteira",
          "R5": "Rede e sync", "R6": "Celular", "R7": "Acabamento", "R8": "Migração", "pós-R9": "Depois do aceite"}

# Mecanismo que some, efeito que fica (seção 5.6 do plano). Chave: (origem, item) ou prefixo.
ABSORBED = {
    ("audiophile", "--hub-notify"): "o download termina dentro do próprio app",
    ("audiophile", "--install-nicotine-plugin"): "o Soulseek é interno",
    ("audiophile", "--hub-setup"): "primeira execução guiada (R7)",
    ("audiophile", "--install-ffmpeg"): "ffmpeg opcional baixado sob demanda (R-D9) — continua, com outro mecanismo",
    ("hub", "nicotine_data_dir"): "o Soulseek é interno",
    ("hub", "staging_dir"): "o download termina dentro do próprio app",
    ("hub", "syncthing_config"): "sincronização própria (R-D3)",
    ("hub", "syncthing_folder_id"): "sincronização própria (R-D3)",
    ("hub", "syncthing_url"): "sincronização própria (R-D3)",
    ("hub", "api_enabled"): "chamadas internas; o celular usa o canal iroh",
    ("hub", "api_port"): "chamadas internas; o celular usa o canal iroh",
    ("hub", "api_bind"): "chamadas internas; o celular usa o canal iroh",
    ("hub", "phone_mailbox"): "o canal iroh funciona em qualquer rede",
    ("hub", "phone_access"): "permissões por aparelho no pareamento (R5)",
    ("hub", "bridge_port"): "o Soulseek é interno",
    ("nicotine", "plugins"): "sistema de plugins em WebAssembly depois do aceite (R-D7)",
    ("dopamine", "enableAudiofiloIntegration"): "a integração é o próprio app",
}
_DS = "design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento"
_STATE = "estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel)"
_INTERNAL = "detalhe interno da implementação atual; não é funcionalidade"
_SOULSEEK_INTERNAL = "o Soulseek é interno"
ABSORBED.update({
    # Nicotine+: aparência e janela
    **{("nicotine", f"ui.{k}"): _DS for k in (
        "dark_mode", "header_bar", "icontheme", "chatme", "chatremote", "chatlocal", "chatcommand", "chathilite",
        "urlcolor", "useronline", "useraway", "useroffline", "usernamestyle", "textbg", "search", "inputcolor",
        "tab_default", "tab_hilite", "tab_changed", "globalfont", "textviewfont", "chatfont", "searchfont",
        "listfont", "browserfont", "transfersfont")},
    **{("nicotine", f"ui.{k}"): _STATE for k in ("width", "height", "xposition", "yposition", "maximized",
                                                  "last_tab_id", "tab_select_previous")},
    ("nicotine", "ui.usernamehotspots"): "nomes de usuário sempre clicáveis, com menu de contexto",
    ("nicotine", "ui.exitdialog"): "fechar vai para a bandeja ou sai conforme a preferência da bandeja (R7)",
    ("nicotine", "ui.tabclosers"): "abas e conversas sempre com botão de fechar e clique do meio",
    ("nicotine", "ui.filemanager"): "abre no gerenciador de arquivos do sistema",
    **{("nicotine", f"columns.{k}"): "um só sistema de colunas (mostrar, ordenar, largura) para todas as listas"
       for k in ("file_search", "download", "upload", "user_browse", "buddy_list", "chat_room")},
    **{("nicotine", f"words.{k}"): "autocompletar no chat com comportamento fixo (usuários, salas, comandos)"
       for k in ("tab", "dropdown", "characters", "roomnames", "buddies", "roomusers", "commands")},
    **{("nicotine", f"logging.{k}"): "registro estruturado com pacote de diagnóstico (um só lugar, níveis)"
       for k in ("debug", "debugmodes", "debuglogsdir", "debug_file_output", "logcollapsed")},
    **{("nicotine", f"logging.{k}"): "data e hora no formato do idioma; histórico carregado ao rolar"
       for k in ("rooms_timestamp", "private_timestamp", "log_timestamp", "readroomlines", "readprivatelines")},
    **{("nicotine", f"players.{k}"): "/np anuncia o que o player interno está tocando"
       for k in ("npothercommand", "npplayer", "npformatlist")},
    ("nicotine", "notifications.notification_popup_sound"): "sons de interface do design system v2",
    ("nicotine", "notifications.notification_window_title"): "contador de não lidos no título e no ícone",
    ("nicotine", "notifications.notification_tab_colors"): _DS,
    ("nicotine", "transfers.afterfinish"): "a esteira processa o download; ganchos próprios via plugins (pós-R9)",
    ("nicotine", "transfers.afterfolder"): "a esteira processa o álbum; ganchos próprios via plugins (pós-R9)",
    # Dopamine
    **{("dopamine", k): _STATE for k in (
        "albumsRightPaneWidthPercent", "foldersLeftPaneWidthPercent", "artistsLeftPaneWidthPercent",
        "artistsRightPaneWidthPercent", "genresLeftPaneWidthPercent", "genresRightPaneWidthPercent",
        "playlistsLeftPaneWidthPercent", "playlistsRightPaneWidthPercent", "selectedCollectionPage",
        "foldersTabOpenedFolder", "foldersTabOpenedSubfolder", "albumsTabSelectedAlbum", "artistsTabSelectedArtist",
        "artistsTabSelectedAlbum", "genresTabSelectedGenre", "genresTabSelectedAlbum",
        "playlistsTabSelectedPlaylistFolder", "playlistsTabSelectedPlaylist", "fullPlayerPositionSizeMaximized",
        "coverPlayerPosition")},
    ("dopamine", "lastFmPassword"): "login do Last.fm pelo navegador; o app nunca guarda a senha",
    ("dopamine", "showWelcome"): "primeira execução guiada (R7)",
    ("dopamine", "logReplayGainAtTrackStart"): "registro estruturado com pacote de diagnóstico",
    ("dopamine", "playerType"): "um só player, com modos completa, capa e mini",
    **{("dopamine", k): _INTERNAL for k in ("event-listener", "file", "dialog", "lifetime", "translator",
                                            "player-switcher", "audiofilo")},
    # Auxio
    **{("auxio", k): _INTERNAL for k in ("fs_cache", "saf_multithread", "library_revision", "util")},
    # Audiophile e hub
    ("audiophile", "--install-shortcut"): "o instalador cria os atalhos",
    ("audiophile", "--export-log"): "pacote de diagnóstico na interface",
    ("audiophile", "--list-formats"): "a interface mostra os formatos",
    ("audiophile", "--list-profiles"): "a interface mostra os perfis",
    ("audiophile", "--hub"): "o hub é o próprio app",
    ("audiophile", "--hub-retry"): "o hub é o próprio app",
    **{("hub", k): "uma só biblioteca dentro do app" for k in ("dopamine_db", "dopamine_playlists_dir",
                                                               "library_json", "do_celular_dir")},
    **{("hub", k): _SOULSEEK_INTERNAL for k in ("bridge_client", "plugin_install")},
    **{("hub", k): "primeira execução guiada (R7)" for k in ("setup", "wizard")},
    ("hub", "service"): "o app roda em segundo plano na bandeja (R7)",
})

# Descartadas: não fazem sentido em 2026. Podar com justificativa (autorizado pelo usuário em 04/12/2026);
# reverter é trocar o estado no CSV.
DISCARDED = {
    ("nicotine", "ctcp.enable"): "CTCP é herança do IRC (respostas de versão/ping por chat); clientes atuais ignoram",
    ("nicotine", "words.autoreplaced"): "substituição automática de palavras no chat; o corretor do sistema cobre",
    ("nicotine", "words.replacewords"): "lista da substituição automática de palavras (descartada)",
    ("nicotine", "words.censored"): "censura das próprias mensagens; uso raríssimo, filtro de palavras-chave cobre",
    ("nicotine", "words.censorwords"): "liga a censura acima (descartada)",
    ("nicotine", "urls.protocols"): "manipuladores de protocolo por app; o sistema abre os links",
    **{("nicotine", f"ui.{k}"): "posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra"
       for k in ("tabmain", "tabrooms", "tabprivate", "tabinfo", "tabbrowse", "tabsearch")},
    **{("nicotine", f"ui.{k}"): "ler mensagens em voz alta por comando externo; leitores de tela fazem isso"
       for k in ("speechenabled", "speechprivate", "speechrooms", "speechcommand")},
    ("auxio", "force_reload_workaround"): "contorno de um defeito antigo do Android; a biblioteca nova não precisa",
}
LATER = {("nicotine", "plugins"): "pós-R9"}


def dopamine(root: Path):
    src = (root / "dopamine-master/src/app/common/settings/settings.base.ts").read_text(encoding="utf-8")
    for name in re.findall(r"public abstract (\w+)", src):
        if name in ("get", "initializeAsync"):
            continue
        phase = "R4" if name.startswith("audiofilo") or name in ("normalizeGenresAutomatically", "curateCollectionAutomatically") else "R2"
        yield "dopamine", "configuração", name, phase
    for svc in sorted(p.name for p in (root / "dopamine-master/src/app/services").iterdir() if p.is_dir()):
        phase = "R4" if svc in ("audiofilo", "curation") else "R2"
        yield "dopamine", "serviço", svc, phase
    routing = (root / "dopamine-master/src/app/app-routing.module.ts").read_text(encoding="utf-8")
    for route in sorted(set(re.findall(r"path: '([a-z-]+)'", routing))):
        yield "dopamine", "tela", route, "R4" if route == "soulseek" else "R2"


SOCIAL = {"chatrooms", "privatechat", "chat_room", "words", "autoreplaced", "interests", "ctcp", "buddy_list", "logging"}


def nicotine(root: Path):
    tree = ast.parse((root / "nicotine-plus-master/pynicotine/config.py").read_text(encoding="utf-8"))
    for node in ast.walk(tree):
        if (isinstance(node, ast.Assign) and isinstance(node.value, ast.Dict) and node.value.keys
                and any(isinstance(t, ast.Attribute) and t.attr == "defaults" for t in node.targets)):
            for sk, sv in zip(node.value.keys, node.value.values):
                section = sk.value
                for k in getattr(sv, "keys", []):
                    if isinstance(k, ast.Constant):
                        yield "nicotine", f"opção [{section}]", f"{section}.{k.value}", "R3s" if section in SOCIAL else "R3"
            break
    for mod in sorted(p.stem for p in (root / "nicotine-plus-master/pynicotine").glob("*.py")):
        if mod.startswith("_") or mod in ("config", "i18n", "utils", "events", "logfacility", "core", "cli"):
            continue
        yield "nicotine", "módulo", mod, "R3s" if mod in ("chatrooms", "privatechat", "interests", "buddies") else "R3"


def auxio(root: Path):
    res = root / "Auxio-dev/app/src/main/res"
    keys = re.findall(r'name="set_key_([a-z_]+)"', (res / "values/settings.xml").read_text(encoding="utf-8"))
    for k in keys:
        yield "auxio", "configuração", k, "R6"
    for pkg in sorted(p.name for p in (root / "Auxio-dev/app/src/main/java/org/oxycblt/auxio").iterdir() if p.is_dir()):
        yield "auxio", "pacote", pkg, "R6"
    yield "auxio", "funcionalidade", "widgets", "R6"
    yield "auxio", "funcionalidade", "android-auto", "R6"


def audiophile(root: Path):
    app = root / "app3/audio_converter"
    opts = set()
    for f in [app / "cli.py", app / "hub/cli_hub.py"]:
        opts.update(re.findall(r'add_argument\(\s*"(--[a-z0-9-]+)"', f.read_text(encoding="utf-8")))
    for o in sorted(opts):
        phase = "R5" if "hub-status" in o else "R4"
        yield "audiophile", "opção de linha de comando", o, phase
    cfg = (app / "hub/config.py").read_text(encoding="utf-8")
    body = cfg.split("class HubConfig", 1)[1].split("\n\n\n", 1)[0]
    for field in re.findall(r"^    ([a-z_]+): ", body, re.MULTILINE):
        yield "hub", "configuração do hub", field, "R5" if field.startswith(("phone", "api", "syncthing")) else "R4"
    for mod in sorted(p.stem for p in (app / "hub").glob("*.py")):
        if mod.startswith("_") or mod in ("http_util", "cli_hub", "config"):
            continue
        phase = "R5" if mod in ("pairing", "mailbox", "syncthing", "api", "phone_stats", "playlist_bridge") else "R4"
        yield "hub", "módulo do hub", mod, phase
    for mod in ("gui", "gui_profiles", "gui_review", "gui_wizard", "tray", "autostart", "watcher", "updates", "profiles", "replaygain", "playlists", "enricher"):
        yield "audiophile", "módulo", mod, "R7" if mod in ("tray", "autostart", "updates") else "R4"


def sync_and_remote(_root: Path):
    for item in ("enviar Opus ao celular", "confirmar 'no celular' por arquivo", "retomar transferência",
                 "nunca mandar arquivo pela metade", "versões de arquivos substituídos", "pastas ignoradas"):
        yield "syncthing", "funcionalidade", item, "R5"
    for item in ("acesso de qualquer rede", "conexão direta com furo de NAT", "relay quando não dá direto"):
        yield "tailscale", "funcionalidade", item, "R5"


def build(root: Path):
    rows = []
    for gen in (dopamine, nicotine, auxio, audiophile, sync_and_remote):
        for origin, kind, item, phase in gen(root):
            rows.append((origin, kind, item, LATER.get((origin, item.split(".")[0]), phase)))
    return rows


CAMPOS = ["id", "origem", "tipo", "item", "fase", "estado", "nota"]
ESTADOS = ("pendente", "feita", "absorvida", "descartada")


def ler_csv(out_csv: Path) -> tuple[dict, list[str]]:
    """Linhas do CSV por ID, e os problemas de formato (colunas a mais ou a menos, ID repetido)."""
    old, problemas = {}, []
    if not out_csv.exists():
        return old, problemas
    with out_csv.open(encoding="utf-8", newline="") as fh:
        leitor = csv.reader(fh)
        cab = next(leitor, [])
        if cab != CAMPOS:
            problemas.append(f"cabeçalho do CSV diferente de {CAMPOS}: {cab}")
        for n, linha in enumerate(leitor, start=2):
            if len(linha) != len(CAMPOS):
                problemas.append(f"linha {n} ({linha[0] if linha else '?'}): {len(linha)} colunas (aspas quebradas?)")
                continue
            r = dict(zip(CAMPOS, linha))
            if r["id"] in old:
                problemas.append(f"linha {n}: ID repetido {r['id']}")
            old[r["id"]] = r
    return old, problemas


def gerar(root: Path, old: dict) -> tuple[list[dict], str]:
    """As linhas (estado marcado à mão preservado) e o texto do `paridade.md`."""
    prefix = {"dopamine": "DOP", "nicotine": "NIC", "auxio": "AUX", "audiophile": "AUD", "hub": "HUB",
              "syncthing": "SYN", "tailscale": "TSC"}
    rows, seen = [], set()
    for origin, kind, item, phase in build(root):
        rid = f"{prefix[origin]}-{re.sub(r'[^A-Za-z0-9]+', '-', item).strip('-').lower()}"
        n = 2
        base = rid
        while rid in seen:
            rid = f"{base}-{n}"
            n += 1
        seen.add(rid)
        discarded = DISCARDED.get((origin, item))
        absorbed = ABSORBED.get((origin, item)) or (origin == "nicotine" and ABSORBED.get((origin, item.split(".")[0])))
        auto_state, auto_note = ("descartada", discarded) if discarded else (
            ("absorvida", absorbed) if absorbed else ("pendente", ""))
        prev = old.get(rid, {})
        # Estado marcado à mão (feita, ou uma revisão) vence; "pendente" antigo cede à regra nova.
        keep = prev.get("estado") not in (None, "", "pendente") and not (
            prev.get("estado") in ("absorvida", "descartada") and prev.get("nota") in ("", None))
        state = prev["estado"] if keep else auto_state
        note = prev.get("nota") if keep and prev.get("nota") else auto_note
        # pendente com nota foi revisto à mão (adiado para outra fase, com o porquê): a nota fica
        if not keep and prev.get("estado") == "pendente" and prev.get("nota"):
            note = prev["nota"]
        # a fase marcada no CSV (revista à mão) vence a regra, mesmo depois de a linha virar feita
        phase = prev.get("fase") or phase
        rows.append({"id": rid, "origem": origin, "tipo": kind, "item": item, "fase": phase, "estado": state,
                     "nota": note})

    by_origin, by_phase = {}, {}
    for r in rows:
        by_origin.setdefault(r["origem"], []).append(r)
        by_phase[r["fase"]] = by_phase.get(r["fase"], 0) + 1
    md = ["# Matriz de paridade", "",
          "Gerada por `tools/paridade.py` a partir do código dos apps atuais. Uma linha por configuração ou",
          "funcionalidade. Estados:", "",
          "- **pendente**: ainda por fazer;",
          "- **feita**: pronta, com o teste que prova na nota;",
          "- **absorvida**: o mecanismo some e o efeito fica (seção 5.6 do plano);",
          "- **descartada**: obsoleta em 2026, podada de propósito, com a justificativa na nota. Critério: só sai o",
          "  que ninguém espera de um app de música e Soulseek moderno (herança do IRC, opções da janela GTK,",
          "  contornos de defeitos antigos). Na dúvida, fica. Autorizado pelo usuário em 04/12/2026; reverter é",
          "  trocar o estado no CSV.", "",
          "Nenhuma fase termina com linha pendente da própria fase.", "",
          f"**Total: {len(rows)} linhas.** Edite o estado e a nota em `paridade.csv`; rodar o script de novo preserva",
          "o que foi marcado.", "", "## Por fase", "", "| Fase | Linhas |", "|---|---|"]
    for ph, name in PHASES.items():
        if ph in by_phase:
            md.append(f"| {ph} — {name} | {by_phase[ph]} |")
    md += ["", "## Por origem", "", "| Origem | Linhas | Pendentes | Feitas | Absorvidas | Descartadas |",
           "|---|---|---|---|---|---|"]
    for o, rs in by_origin.items():
        md.append(f"| {o} | {len(rs)} | " + " | ".join(str(sum(r['estado'] == e for r in rs))
                                                       for e in ("pendente", "feita", "absorvida", "descartada")) + " |")
    disc = [r for r in rows if r["estado"] == "descartada"]
    md += ["", "## Descartadas", "", "| ID | Item | Por quê |", "|---|---|---|"]
    md += [f"| `{r['id']}` | `{r['item']}` | {r['nota']} |" for r in disc]
    for o, rs in by_origin.items():
        md += ["", f"## {o}", "", "| ID | Tipo | Item | Fase | Estado | Nota |", "|---|---|---|---|---|---|"]
        md += [f"| `{r['id']}` | {r['tipo']} | `{r['item']}` | {r['fase']} | {r['estado']} | {r['nota']} |" for r in rs]
    return rows, "\n".join(md) + "\n"


def conferir(root: Path) -> int:
    """Portão do aceite (R9.3). Falha se: o CSV tiver linha quebrada; houver linha pendente; uma linha não
    tiver nota (a feita diz o que prova, a absorvida e a descartada dizem por quê); o estado não for um dos
    quatro; os apps antigos tiverem algo que a matriz não conhece (ou a matriz algo que eles não têm mais);
    o `paridade.md` não for o que o CSV gera (editado à mão sem passar pelo CSV)."""
    out_csv = HERE / "docs/paridade.csv"
    old, problemas = ler_csv(out_csv)
    rows, md = gerar(root, old)
    problemas += [f"{r['id']}: novo nos apps antigos, fora da matriz (rode o script sem --conferir)"
                  for r in rows if r["id"] not in old]
    ids = {r["id"] for r in rows}
    problemas += [f"{i}: está na matriz mas não existe mais nos apps antigos" for i in old if i not in ids]
    for r in old.values():
        if r["estado"] not in ESTADOS:
            problemas.append(f"{r['id']}: estado desconhecido {r['estado']!r}")
        elif r["estado"] == "pendente":
            problemas.append(f"{r['id']}: pendente ({r['fase']}) — {r['nota'] or 'sem nota'}")
        elif not r["nota"].strip():
            problemas.append(f"{r['id']}: {r['estado']} sem nota")
    arq_md = HERE / "docs/paridade.md"
    atual = arq_md.read_text(encoding="utf-8") if arq_md.exists() else ""
    if atual.replace("\r\n", "\n") != md:
        problemas.append("docs/paridade.md diferente do que o CSV gera (edite o CSV e rode o script)")
    conta = {e: sum(r["estado"] == e for r in old.values()) for e in ESTADOS}
    if problemas:
        print(f"matriz NÃO conferida: {len(problemas)} problema(s)")
        for p in problemas:
            print("  -", p)
        return 1
    print(f"matriz conferida: {len(old)} linhas, nenhuma pendente;", conta)
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("root", nargs="?", default=str(DEFAULT_ROOT))
    ap.add_argument("--conferir", action="store_true", help="só confere (portão do aceite); não grava nada")
    args = ap.parse_args()
    root = Path(args.root)
    if args.conferir:
        return conferir(root)
    out_csv = HERE / "docs/paridade.csv"
    old, problemas = ler_csv(out_csv)
    if problemas:
        print("CSV com problemas; arrume antes de gerar (nada foi gravado):")
        for p in problemas:
            print("  -", p)
        return 1
    rows, md = gerar(root, old)
    out_csv.parent.mkdir(exist_ok=True)
    with out_csv.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=CAMPOS)
        w.writeheader()
        w.writerows(rows)
    (HERE / "docs/paridade.md").write_text(md, encoding="utf-8", newline="\n")
    by_phase = {}
    for r in rows:
        by_phase[r["fase"]] = by_phase.get(r["fase"], 0) + 1
    print(f"{len(rows)} linhas;", {e: sum(r['estado'] == e for r in rows) for e in ESTADOS},
          ", ".join(f"{k}={v}" for k, v in by_phase.items()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
