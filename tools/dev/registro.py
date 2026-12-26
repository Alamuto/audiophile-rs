"""Prova, no código, que toda ação dos dois apps passa pelo registro e que nenhum texto da pessoa entra nele
(docs/REGISTRO.md).

    python -X utf8 tools/dev/registro.py [--lista]

O registro nasce em poucos pontos: no PC, `registro_ui.rs` (cliques, teclas, tarefas, ações); no celular, `Toques.kt`,
`Componentes.kt` e `Registro.kt`. Quem usa os do GPUI ou do Compose direto faz uma ação que ninguém vê num relato: aqui
falha. Também falha o texto que não é do programa: o compilador do Rust barra (os valores não aceitam `String`), e no
Kotlin quem barra é esta checagem. Exceção explicada: `registro-direto: MOTIVO` num comentário, na linha ou até 3 acima.
`--lista` conta os pontos de cada tipo. Sai com código 1 e a lista quando acha algum.
"""

import glob
import re
import sys

import travas

PC = "crates/ui-desktop/src"
CEL = "android/app/src/main/java/app/audiophile"
MARCA = "registro-direto:"

# (o que não pode, onde não vale a regra, o que usar)
REGRAS_PC = [
    (r"\bcx\s*\.\s*listener\(", (), "`cx.ouvir`"),
    (r"\bcx\s*\.\s*spawn\(", (), "`cx.tarefa`"),
    (r"\bcx\s*\.\s*spawn_in\(", (), "`cx.tarefa_em`"),
    (r"background_executor\(\)\s*\.\s*spawn\(", (), "`.rodar`"),
    (r"\.\s*executar_ja\(", ("registro_ui.rs",), "`executar`"),
]
BLOCOS_PC = [(r"\.on_(?:click|mouse_down|mouse_up|key_down|drag|drop|scroll_wheel|action)(?:::<[^>]*>)?\(", r"\.ouvir\(|\bouvir\(", 6, "`on_click(cx.ouvir(…))`")]
REGRAS_MOTOR = [
    (r"\bthread::spawn\(|\bthread::Builder::new\(", (), "`trilha::em_fundo`"),
    (r"\.\s*(?:call|send|send_json|send_form|send_string|send_bytes|send_empty)\(\)\s*(?:$|\?|\.|\{)", ("crates/core-meta/src/http.rs",), "`core_meta::http::medir`"),
]
REGRAS_CEL = [
    (r"\.(?:clickable|combinedClickable|toggleable|selectable|draggable)\s*[({]", ("ui/Componentes.kt",), "`Modifier.toque`"),
    (r"(?<!fun )\bBackHandler\b\s*[({]", ("ui/Toques.kt",), "`AoVoltar`"),
    (r"\brememberCoroutineScope\s*[({]", ("ui/Toques.kt",), "`escopoDaTela()`"),
    (r"(?<!\w)CoroutineScope\((?!.*AcaoNaTarefa)", (), "um escopo com `AcaoNaTarefa()`"),
    (r"\bonClick\s*=", ("ui/Componentes.kt",), "`Modifier.toque`"),
    (r"\bfixo\((?!\")", (), "um texto escrito ali mesmo: `fixo(\"…\")`"),
    (r"\bfixo\(\"[^\"]*\$", (), "`fixo` sem variáveis"),
    (r"\bRegistro\.(?:passo|i|w|e|continuo|acao|medir|digitou)\((?!\"|$)", (), "o nome da ação escrito ali mesmo"),
    (r"\bRegistro\.(?:passo|i|w|e|continuo|acao|medir|digitou)\(\"[^\"]*\$", (), "o nome da ação sem variáveis"),
    (r"(?<![\w.])chave\((?!t: String|atualize\)|agora\?\.lugar\)|caminho\)|c\)|lugar\)|d\.lugar\)|e\.pc\.caminho\)|f\.sampleMimeType\)|op\.optString|versao\(ctx\)|\(x as|\"|it\)|a: String|candidato|consulta)", (), "`chave` só para palavras do protocolo; confira e ponha aqui"),
    (r"(?<!\w)ModalBottomSheet\(", ("ui/Fila.kt",), "`Folha(\"Nome\", …)`"),
    (r"(?<!fun )(?<!\w)Folha\((?!\")", (), "o nome da folha escrito ali mesmo"),
    (r"\bkotlin\.runCatching\b", ("Registro.kt",), "o `runCatching` do app, que registra a falha"),
    (r"\btrilha(?:Linha|Comecar|Continuo|Momento|Terminar|Marcar)\(", ("Registro.kt",), "`Registro`"),
]
# um texto que o Kotlin monta, mas só de pedaços do programa ou do sistema
DADO_BOM = re.compile(
    r"Dado\(\"[nd]\",|"
    r"Dado\(\"f\", (?:if \(v\) \"sim\" else \"nao\"|v\?\.name \?: \"-\"|v\.name|\"[^\"$]*\"|campo\)|it\)|t\)|t\.chave|s\.toString\(\)|"
    r"chave\)|v\.ifEmpty|x\.javaClass\.simpleName|KeyEvent\.keyCodeToString|android\.view\.KeyEvent\.keyCodeToString|x\.errorCodeName|n\.substringAfterLast|"
    r"t\)|entrada|decodificador|formato|medida|pista|ondeSai\(\)|g\)|tipo\)|id\))|"
    r"Dado\(\"(?:c\$tipo|t|l|m|k)\","
)
# gestos e campos de texto: o registro tem de estar no próprio bloco
BLOCOS_CEL = [
    (r"\.pointerInput\(", r"\bgesto\(|\btocou\(|longo\(\)", 34, "`gesto(…)` no que o gesto faz"),
    (r"(?<!\w)BasicTextField\(", r"Registro\.digitou\(", 8, "`Registro.digitou(…)`"),
    (r"\bKeyboardActions\(", r"\bgesto\(", 1, "`gesto(\"teclado.concluiu\")`"),
    (r"(?<!\w)Dialog\(", r"\bgesto\(", 2, "`gesto(\"dialogo.fechou_por_fora\")`"),
    (r"\bopenConnection\(\)", r"Registro\.", 60, "`Registro.medir` ou o resultado anotado"),
]


def marcada(linhas, i):
    return any(MARCA in linhas[j] for j in range(max(0, i - 3), i + 1))


def main():
    ruins, contas = [], {}
    def olhar(arquivos, regras, blocos=(), kotlin=False):
        for p in arquivos:
            p = p.replace("\\", "/")
            if travas.eh_teste(p) or "/bancada/" in p:
                continue
            linhas = open(p, encoding="utf8").read().split("\n")
            teste = travas.linhas_de_teste(linhas) if not kotlin else set()
            for i, l in enumerate(linhas):
                if i in teste or l.lstrip().startswith(("//", "*", "/*", "import ", "use ")):
                    continue
                l = travas.sem_comentario(l)
                for pat, menos, usar in regras:
                    if re.search(pat, l) and not p.endswith(tuple(menos) or ("\0",)) and not marcada(linhas, i):
                        ruins.append((p, i + 1, usar, l.strip()))
                for pat, tem, quantas, usar in blocos:
                    if re.search(pat, l):
                        contas[pat] = contas.get(pat, 0) + 1
                        if not re.search(tem, "\n".join(linhas[i : i + quantas])) and not marcada(linhas, i):
                            ruins.append((p, i + 1, usar, l.strip()))
                if kotlin and "Dado(\"" in l and len(re.findall(r"\bDado\(\"", l)) > len(DADO_BOM.findall(l)) and not marcada(linhas, i):
                    ruins.append((p, i + 1, "`cod`, `tamanho` ou `limpo`, ou um texto do programa em DADO_BOM", l.strip()))

    for p in glob.glob(f"{CEL}/*/**/*.kt", recursive=True):
        t = open(p, encoding="utf8").read()
        if "runCatching" in t and "import app.audiophile.runCatching\n" not in t:
            ruins.append((p, 1, "`import app.audiophile.runCatching`", "o runCatching do Kotlin engole a falha"))
    rs = lambda d: glob.glob(f"{d}/**/*.rs", recursive=True)
    olhar(rs(PC), REGRAS_PC, BLOCOS_PC)
    olhar(sum((rs(f"crates/{c}/src") for c in ("engine", "sync", "core-meta", "ui-desktop")), []), REGRAS_MOTOR)
    olhar(glob.glob(f"{CEL}/**/*.kt", recursive=True), REGRAS_CEL, BLOCOS_CEL, kotlin=True)
    for p, n, usar, l in ruins:
        print(f"{p}:{n}: sem registro; use {usar}\n    {l[:150]}")
    if "--lista" in sys.argv:
        t = lambda d, e, pat: sum(len(re.findall(pat, open(p, encoding="utf8").read())) for p in glob.glob(f"{d}/**/*.{e}", recursive=True) if "bancada" not in p)
        print("PC: cliques e teclas", t(PC, "rs", r"\.ouvir\("), "| tarefas", t(PC, "rs", r"\.(?:tarefa|tarefa_em|rodar)\("))
        print("celular: botões", t(CEL, "kt", r"\.toque\(|BotaoIcone\("), "| gestos", t(CEL, "kt", r"\bgesto\("), "| eventos", t(CEL, "kt", r"Registro\.(?:i|w|e|passo|acao|medir)\("))
    if ruins:
        print(f"{len(ruins)} lugares fora do registro (docs/REGISTRO.md)")
        return 1
    print("registro: tudo passa pelos pontos centrais")
    return 0


if __name__ == "__main__":
    sys.exit(main())
