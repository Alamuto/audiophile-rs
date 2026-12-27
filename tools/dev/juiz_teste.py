"""As regras do juiz do registro (tools/dev/juiz.py) com registros inventados: cada uma acusa o defeito dela e cala no
caso bom ao lado. Roda em menos de um segundo.

    python -X utf8 tools/dev/juiz_teste.py
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import juiz  # noqa: E402

REF = {"erros": {"AVISO tela.erro onde=esteira/mod.rs em=Pedir": ["normal"]}, "repete": {"audio.erro": 50}}


def reg(*linhas, passo_ms=10):
    """`TIPO texto` ou `(ms, "TIPO texto")` vira uma linha do registro."""
    out, ms = [], 0
    for n, l in enumerate(linhas, 1):
        if isinstance(l, tuple):
            ms, l = l
        tipo, texto = l.split(" ", 1)
        out.append(f"26/12 {10 + ms // 3600000:02}:{ms // 60000 % 60:02}:{ms // 1000 % 60:02}.{ms % 1000:03} {tipo} s3ss.{n} {texto}")
        ms += passo_ms
    return juiz.ler("\n".join(out))


def regras(linhas, **k):
    return [f["regra"] for f in juiz.julgar(linhas, ref=REF, **k)["falhas"]]


def clique(**k):
    return [{"marca": 1, "gesto": "clicar", "alvo": "barra.tocar", "vale": True, "dialogo": False, **k}]


class Juiz(unittest.TestCase):
    def test_le_o_relato_sem_repetir_e_na_ordem(self):
        a = "26/12 00:16:09.995 PASSO m2q7.2 toque.botao tela=Pedido botao=Escolher esta fonte op=12"
        b = "26/12 00:16:09.990 app m2q7.1 tela.mudou para=Pedido"
        v = juiz.ler(f"# Passos\n{a}\n# Detalhe\n{b}\n{a}\nlixo\n")
        self.assertEqual([l.n for l in v], [1, 2])
        self.assertEqual(v[1].campos["botao"], "Escolher esta fonte")
        self.assertEqual(v[1].op, "12")

    def test_mudo(self):
        so_mouse = reg("PASSO bancada.marca n=1 o_que=clicar", "app mouse como=clique x=1 y=2", "PASSO bancada.marca n=2 o_que=clicar", "app algo")
        self.assertEqual(regras(so_mouse, gestos=clique()), ["mudo"])
        self.assertEqual(regras(so_mouse, gestos=clique(vale=False)), [])
        self.assertEqual(regras(so_mouse, gestos=clique(dialogo=True)), [])
        self.assertEqual(regras(so_mouse, gestos=clique(dialogo=True, alvo="dialogo.ok")), ["mudo"])
        falou = reg("PASSO bancada.marca n=1 o_que=clicar", "PASSO clique onde=topo.rs:4 de=clique")
        self.assertEqual(regras(falou, gestos=clique()), [])

    def test_sem_fim(self):
        self.assertEqual(regras(reg("PASSO Pedir de=clique op=1")), ["sem_fim"])
        self.assertEqual(regras(reg("PASSO Pedir de=clique op=1", "FEITO Pedir res=ok ms=2 op=1")), [])
        # a tarefa continua: só é defeito se passar do prazo
        anda = ["PASSO Pedir de=clique op=1", "FEITO Pedir res=andando ms=2 op=1"]
        self.assertEqual(regras(reg(*anda, (30_000, "app x"))), [])
        self.assertEqual(regras(reg(*anda, (90_000, "app x"))), ["sem_fim"])
        # um passo dentro da ação de outro não começa nada
        self.assertEqual(regras(reg("app Som op=1", "PASSO tela.mudou mudou=tela:a>b op=1")), [])

    def test_calada(self):
        f = ["PASSO Pedir de=clique op=1", "FEITO Pedir res=falhou motivo=esteira.rs:3 ms=2 op=1"]
        self.assertEqual(regras(reg(*f)), ["calada"])
        self.assertEqual(regras(reg(f[0], "app tela.aviso onde=esteira.rs:3 op=1", f[1])), [])
        self.assertEqual(regras(reg(*f, "PASSO tela.mudou mudou=dialogo:nada>Erro de=app")), [])
        # o registro calou o aviso repetido, mas ele saiu do mesmo lugar do código
        self.assertEqual(regras(reg(*f, (5_000, "app repetiu vezes=3 em_s=9 como: tela.erro onde=esteira.rs:3 motivo=-"))), [])
        # o aviso de outra coisa, bem depois, não conta
        self.assertEqual(regras(reg(*f, (5_000, "app tela.aviso onde=outro.rs:3"))), ["calada"])

    def test_erro_novo(self):
        novo = reg("AVISO audio.erro alvo=faixa:q49yt1 motivo=não abriu (os error 5)")
        self.assertEqual(regras(novo), ["erro_novo"])
        velho = reg("PASSO Pedir op=1", "AVISO tela.erro onde=esteira/mod.rs:691 motivo=- op=1", "FEITO Pedir res=falhou op=1")
        self.assertEqual(regras(velho), [])
        # o mesmo erro, por outra ação ou noutra condição, é novo
        outra = reg("PASSO Apagar op=1", "AVISO tela.erro onde=esteira/mod.rs:691 motivo=- op=1", "FEITO Apagar res=falhou op=1")
        self.assertEqual(regras(outra), ["erro_novo"])
        self.assertEqual(regras(velho, condicao="disco cheio"), ["erro_novo"])
        # a pressa da máquina não é erro
        self.assertEqual(regras(reg("AVISO interface.presa ha_ms=2602 fazendo=-")), [])

    def test_a_forma_nao_leva_nada_da_pessoa_nem_do_idioma(self):
        a, b = reg("AVISO audio.erro alvo=faixa:q49yt1 motivo=não achei o arquivo (os error 2)",
                   "AVISO audio.erro alvo=faixa:zzzzzz motivo=file not found (os error 2)")
        self.assertEqual(juiz.assinatura(a), juiz.assinatura(b))
        self.assertNotIn("faixa", juiz.assinatura(a))

    def test_o_pc_fora_e_uma_causa_so(self):
        f = lambda t: juiz.assinatura(reg(t)[0], "toque.botao")
        a = f("AVISO pc.chamada qual=Eu res=falhou codigo=unavailable motivo=sem contato com o PC: timed out")
        self.assertEqual(a, f("AVISO pc.chamada qual=Pedir res=falhou codigo=unavailable motivo=sem contato com o PC: closed"))
        self.assertNotEqual(a, f("AVISO pc.chamada qual=Eu res=falhou codigo=interno motivo=database is locked"))

    def test_cada_aviso_de_erro_tem_a_sua_forma(self):
        f = lambda t: juiz.assinatura(reg(t)[0], "toque.botao")
        self.assertNotEqual(f("AVISO aviso.erro texto=O_PC_não_respondeu"), f("AVISO aviso.erro texto=Não_deu_para_salvar"))

    def test_laco(self):
        muitas = reg("app pc.ligando", "app repetiu vezes=496 em_s=60 como: pc.ligando tentativa=3")
        self.assertEqual(regras(muitas), ["laco"])
        self.assertEqual(regras(muitas, escala=10), [])
        self.assertEqual(regras(reg("app repetiu vezes=140 em_s=60 como: audio.erro alvo=faixa:q49yt1")), [])
        # mexer o mouse não é laço
        self.assertEqual(regras(reg("app repetiu vezes=5000 em_s=60 como: mouse como=clique")), [])

    def test_a_linha_do_tempo_guarda_o_que_falhou(self):
        v = reg("PASSO Pedir op=1", *["app x"] * 300)
        t = juiz.linha_do_tempo(v, [juiz.falha("sem_fim", "", v[0])], quantas=50)
        self.assertEqual((len(t), t[0][1], t[0][3]), (51, "PASSO", True))

    def test_sem_registro_reprova(self):
        l = [{"caso": "tela:inicio", "registro": {"de": 1, "ate": 2, "gestos": []}}]
        juiz.julgar_processo("nao/existe", l, {}, {}, REF)
        self.assertEqual(l[0]["registro"]["falhas"][0]["regra"], "sem_registro")

    def test_a_rodada_inteira_do_emulador_tambem_e_julgada(self):
        import tempfile

        with tempfile.TemporaryDirectory() as d:
            with open(os.path.join(d, "trilha.txt"), "w", encoding="utf8") as f:
                f.write("27/12 13:56:03.317 ERRO krmf.40 [iroh] Endpoint dropped without calling close\n27/12 13:56:04.000 AVISO krmf.41 tela.parada ha_ms=1000\n")
            ruins, lentas = juiz.julgar_rodada(d, "aparelho", REF)
            self.assertEqual([x["regra"] for x in ruins], ["erro_novo"])
            self.assertEqual(len(lentas), 1)
        self.assertEqual(juiz.julgar_rodada("nao/existe", "aparelho", REF)[0][0]["regra"], "sem_registro")

    def test_velocidade_do_som_com_a_posicao_aos_saltos(self):
        """O Android dá a posição de 200 em 200 ms: isso não é som acelerado, e um som acelerado aparece do mesmo jeito."""
        import bancada_som

        def medida(v):
            p = [[t, int(t * v) // 200 * 200] for t in range(0, 8_100, 100)]
            return bancada_som.velocidade_de({"pontos": p, "andou": p[-1][1], "passou": p[-1][0]})

        for v in (0.95, 1.0, 1.09, 2.0):
            self.assertAlmostEqual(medida(v), v, delta=0.01)


if __name__ == "__main__":
    unittest.main()
