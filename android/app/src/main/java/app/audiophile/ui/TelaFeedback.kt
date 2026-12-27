package app.audiophile.ui

import app.audiophile.Registro
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.audiophile.Feedback
import app.audiophile.estado
import app.audiophile.runCatching
import app.audiophile.tema.Icones
import app.audiophile.tema.LocalPaleta
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tema.estilo
import app.audiophile.tr
import app.audiophile.trf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.AndamentoRelato
import uniffi.audiophile_nucleo.EnvioRelato
import uniffi.audiophile_nucleo.GravidadeRelato
import uniffi.audiophile_nucleo.TipoRelato

private fun icone(t: TipoRelato) =
    when (t) {
        TipoRelato.PROBLEMA -> Icones.bug
        TipoRelato.IDEIA -> Icones.lightbulb
        TipoRelato.OPINIAO -> Icones.messageSquareHeart
        TipoRelato.QUEDA -> Icones.circleAlert
    }

private fun nome(t: TipoRelato) =
    when (t) {
        TipoRelato.PROBLEMA -> tr("Problema")
        TipoRelato.IDEIA -> tr("Ideia")
        TipoRelato.OPINIAO -> tr("Opinião")
        TipoRelato.QUEDA -> tr("O app fechou sozinho")
    }

/** A chave única dos dados anônimos (no Feedback, em Configurações e nas boas-vindas): fica como a pessoa deixar. */
@Composable
fun ChaveDados() {
    Interruptor(
        Icones.send,
        tr("Enviar dados anônimos"),
        tr("O que você faz no app, o que ele faz sozinho, os ajustes e o estado do aparelho, nos relatos e quando ele cair. Sem nomes de música, buscas ou senhas. Fica ligado até você desligar."),
        estado.prefs.dadosAnonimos,
    ) { estado.prefs.dadosAnonimos = it }
}

/** O Feedback no celular: relatar um problema, sugerir, opinar e acompanhar o que já foi enviado. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TelaFeedback(nav: Navegacao, pad: PaddingValues) {
    val f = Feedback
    LazyColumn(Modifier.fillMaxSize().background(cores.bg).imePadding(), contentPadding = pad) {
        item(key = "topo") {
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(comLetra(56.dp)).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(tr("Feedback"), Tokens.tipoHeadline)
            }
        }
        item(key = "intro") {
            Texto(
                tr("O Audiophile é feito por uma pessoa só, no tempo livre. Não vejo o que acontece no seu celular: só fico sabendo de um problema quando alguém me conta. Cada relato, mesmo pequeno, me ajuda a consertar e a escolher o que fazer em seguida. Obrigado por estar aqui."),
                Tokens.tipoCallout,
                cores.textMuted,
                linhas = 14,
                modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2),
            )
        }
        item(key = "tipo") {
            FlowRow(
                Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x3),
                horizontalArrangement = Arrangement.spacedBy(Tokens.x2),
                verticalArrangement = Arrangement.spacedBy(Tokens.x2),
            ) {
                Chip(tr("Relatar um problema"), f.tipo == TipoRelato.PROBLEMA) { f.tipo = TipoRelato.PROBLEMA }
                Chip(tr("Sugerir uma ideia"), f.tipo == TipoRelato.IDEIA) { f.tipo = TipoRelato.IDEIA }
                Chip(tr("Dizer o que achou"), f.tipo == TipoRelato.OPINIAO) { f.tipo = TipoRelato.OPINIAO }
            }
        }
        if (f.tipo == TipoRelato.OPINIAO) {
            item(key = "nota") {
                Rotulado(tr("De 1 a 5, quanto você gosta do app?")) {
                    Row {
                        for (n in 1..5) {
                            val cheia = n <= (f.nota ?: 0)
                            BotaoIcone(if (cheia) Icones.starFill else Icones.star, "$n", if (cheia) acento else cores.textMuted) { f.nota = if (f.nota == n) null else n }
                        }
                    }
                }
            }
        }
        val perguntas = Feedback.PERGUNTAS.withIndex().filter { it.value.tipo == f.tipo }
        items(perguntas.size, key = { "p${perguntas[it].index}" }) { k ->
            val (i, p) = perguntas[k]
            Rotulado(tr(p.titulo)) { Campo(f.textos[i], tr(p.titulo), tr(p.dica), if (k == 0) 96.dp else 56.dp) { f.textos[i] = it } }
        }
        if (f.tipo == TipoRelato.PROBLEMA) {
            item(key = "grau") {
                Rotulado(tr("Quanto atrapalha?")) {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(Tokens.x2), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                        for ((g, r) in listOf(GravidadeRelato.IMPEDE to tr("Impede de usar"), GravidadeRelato.INCOMODA to tr("Incomoda"), GravidadeRelato.DETALHE to tr("É um detalhe"))) {
                            Chip(r, f.gravidade == g) { f.gravidade = g.takeIf { f.gravidade != g } }
                        }
                    }
                }
            }
        }
        item(key = "contato") {
            val d = tr("E-mail, só se quiser resposta (opcional)")
            Box(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) { Campo(f.contato, d, d, 24.dp, email = true) { f.contato = it } }
        }
        item(key = "dados") { ChaveDados() }
        if (f.tipo == TipoRelato.PROBLEMA && estado.prefs.dadosAnonimos) {
            item(key = "musicas") {
                Interruptor(Icones.listMusic, tr("Deixar os nomes das músicas"), tr("Só neste relato, quando o problema é com uma faixa ou um álbum específico"), f.comMusicas) { f.comMusicas = it }
            }
        }
        item(key = "seguir") {
            Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x3)) {
                Texto(tr("Na próxima tela você lê tudo o que vai sair, antes de mandar."), Tokens.tipoCaption, cores.textMuted, linhas = 3)
                Spacer(Modifier.height(Tokens.x3))
                BotaoLargo(if (f.ocupado) tr("Um instante…") else tr("Continuar"), ativo = !f.ocupado) { f.rever() }
            }
        }
        val e = f.envios
        if (e != null && e.envios.isNotEmpty()) {
            item(key = "envios-t") { Texto(tr("Meus envios"), Tokens.tipoTitle2, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x5, bottom = Tokens.x2)) }
            items(e.envios, key = { it.id }) { LinhaEnvio(it) }
        }
        if (e != null) {
            item(key = "codigo") {
                Spacer(Modifier.height(Tokens.x4))
                Opcao(
                    Icones.refreshCw,
                    trf("Código desta instalação: {c}", "c" to e.instalacao),
                    tr("Aleatório, para eu saber que dois relatos vieram do mesmo lugar, sem saber de quem. Toque para trocar."),
                ) {
                    f.novoCodigo()
                    Ui.avisar(tr("Código trocado: os próximos relatos não se ligam aos anteriores."))
                }
            }
        }
    }
}

@Composable
private fun Rotulado(rotulo: String, conteudo: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4, vertical = Tokens.x2)) {
        Texto(rotulo, Tokens.tipoBody, peso = 600, linhas = 2)
        Spacer(Modifier.height(Tokens.x2))
        conteudo()
    }
}

@Composable
private fun Campo(valor: String, rotulo: String, dica: String, altura: Dp, email: Boolean = false, mudar: (String) -> Unit) {
    BasicTextField(
        valor,
        { mudar(it.take(if (email) 200 else 4000)); Registro.digitou("relato", it) },
        Modifier.fillMaxWidth().semantics { contentDescription = rotulo },
        textStyle = estilo(Tokens.tipoBody, cores.text),
        singleLine = email,
        cursorBrush = SolidColor(acento),
        keyboardOptions = if (email) KeyboardOptions(keyboardType = KeyboardType.Email) else KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
        decorationBox = { campo ->
            Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(Tokens.raioMedium)).background(cores.surfaceRaised).padding(Tokens.x3).heightIn(min = altura)) {
                if (valor.isEmpty()) Texto(dica, Tokens.tipoBody, cores.textFaint, linhas = 2)
                campo()
            }
        },
    )
}

@Composable
private fun BotaoLargo(rotulo: String, modifier: Modifier = Modifier.fillMaxWidth(), ativo: Boolean = true, secundario: Boolean = false, acao: () -> Unit) {
    Box(
        modifier.height(comLetra(48.dp))
            .alpha(if (ativo) 1f else 0.5f)
            .clip(RoundedCornerShape(Tokens.raioPill))
            .background(if (secundario) cores.surfaceOverlay else acento)
            .toque(0.97f, rotulo) { if (ativo) acao() }
            .padding(horizontal = Tokens.x4),
        contentAlignment = Alignment.Center,
    ) {
        Texto(rotulo, Tokens.tipoHeadline, if (secundario) cores.text else LocalPaleta.current.sobreAcento)
    }
}

@Composable
private fun LinhaEnvio(e: EnvioRelato) {
    val (texto, cor) =
        when (e.andamento) {
            AndamentoRelato.NA_FILA -> tr("Na fila: sai quando houver conexão") to cores.textMuted
            AndamentoRelato.RECEBIDO -> tr("Recebido") to acento
            AndamentoRelato.EM_ANDAMENTO -> tr("Em andamento") to Tokens.tomWarn
            AndamentoRelato.RESOLVIDO -> (if (e.versao.isEmpty()) tr("Resolvido") else trf("Resolvido na versão {v}", "v" to e.versao)) to Tokens.tomOk
            AndamentoRelato.RECUSADO -> tr("Recusado") to Tokens.tomError
        }
    // sem texto (uma queda), o tipo já é o título
    val titulo = e.titulo.ifEmpty { nome(e.tipo) }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp).toque(0.99f, titulo) { Feedback.ver(e.id) }.padding(start = Tokens.x4, top = Tokens.x2, bottom = Tokens.x2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icone(e.tipo), null, Modifier.size(22.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x4))
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoBody)
            Texto(texto, Tokens.tipoCaption, cor)
            val sub = listOfNotNull(nome(e.tipo).takeIf { e.titulo.isNotEmpty() }, e.numero?.let { trf("nº {n}", "n" to it) }, quandoCurto(e.criado))
            Texto(sub.joinToString(" · "), Tokens.tipoCaption, cores.textMuted)
        }
        BotaoIcone(Icones.x, tr("Tirar da lista"), cores.textMuted, 18.dp) { Feedback.esquecer(e.id) }
    }
}

/** Tudo o que vai sair (ou saiu), linha por linha, com Enviar e Salvar em arquivo. */
@Composable
fun FolhaPrevia(p: Feedback.Previa) {
    val fechar = { Feedback.previa = null }
    val ctx = LocalContext.current
    val escopo = app.audiophile.ui.escopoDaTela()
    val salvar =
        rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/plain")) { uri ->
            if (uri != null) {
                escopo.launch {
                    val r =
                        withContext(Dispatchers.IO) {
                            runCatching { ctx.contentResolver.openOutputStream(uri, "wt")!!.bufferedWriter().use { w -> w.write(p.linhas.joinToString("\n")) } }
                        }
                    Ui.avisar(r.fold({ tr("Relato salvo") }, { trf("Não deu: {e}", "e" to it.message) }))
                }
            }
        }
    Folha("Previa", fechar, cheia = true) {
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto(if (p.enviado) tr("O que foi enviado") else tr("O que vai sair"), Tokens.tipoTitle2)
            Spacer(Modifier.height(Tokens.x2))
            Texto(
                if (p.enviado) tr("Foi isto que saiu do seu celular.")
                else tr("É isto, e só isto, que sai do seu celular. Vai para uma caixa privada que só o desenvolvedor lê. Os códigos entre < > estão no lugar de nomes, arquivos e endereços.") + " " + tr("Faixas, álbuns e pessoas viram códigos, como faixa:a1b2c3. O mesmo código é sempre a mesma coisa, e não dá para voltar dele ao nome."),
                Tokens.tipoCallout,
                cores.textMuted,
                linhas = 14,
            )
            Spacer(Modifier.height(Tokens.x3))
            // linha a linha: o registro pode ter milhares
            LazyColumn(
                Modifier.weight(1f, fill = false).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioMedium)).background(cores.surfaceOverlay),
                contentPadding = PaddingValues(Tokens.x3),
            ) {
                items(p.linhas) { Texto(it, Tokens.tipoCaption, linhas = 400) }
            }
            Row(Modifier.fillMaxWidth().padding(vertical = Tokens.x4), horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                BotaoLargo(tr("Salvar em arquivo"), Modifier.weight(1f), secundario = true) { salvar.launch("audiophile-relato-${p.relato.id().take(8)}.txt") }
                if (!p.enviado) BotaoLargo(tr("Enviar"), Modifier.weight(1f)) { Feedback.enviar() }
            }
        }
    }
}

/** Depois de uma queda, com a chave desligada: mandar, ver antes, ou não. */
@Composable
fun DialogoQueda() {
    Dialogo({ Feedback.responderQueda(mandar = false) }) {
        Texto(tr("O app fechou sozinho da última vez"), Tokens.tipoTitle2, linhas = 3)
        Spacer(Modifier.height(Tokens.x2))
        Texto(
            tr("Desculpe por isso. Se você mandar o relatório, consigo ver o que levou ao erro e corrigir. Ele não leva seu nome, suas senhas nem suas músicas."),
            Tokens.tipoCallout,
            cores.textMuted,
            linhas = 8,
        )
        Spacer(Modifier.height(Tokens.x2))
        // sem o ícone e o recuo da linha de configuração: a janela é estreita
        val t = tr("Enviar dados anônimos")
        Row(Modifier.fillMaxWidth().toque(0.99f, t) { estado.prefs.dadosAnonimos = !estado.prefs.dadosAnonimos }.padding(vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Texto(t, Tokens.tipoBody, linhas = 2)
                Texto(tr("O que você faz no app, o que ele faz sozinho, os ajustes e o estado do aparelho, nos relatos e quando ele cair. Sem nomes de música, buscas ou senhas. Fica ligado até você desligar."), Tokens.tipoCaption, cores.textMuted, linhas = 6)
            }
            Spacer(Modifier.width(Tokens.x3))
            Chave(estado.prefs.dadosAnonimos) { estado.prefs.dadosAnonimos = it }
        }
        Spacer(Modifier.height(Tokens.x3))
        Column(verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
            BotaoLargo(tr("Mandar")) { Feedback.responderQueda(mandar = true) }
            BotaoLargo(tr("Ver o relatório"), secundario = true) { Feedback.responderQueda(mandar = false, ver = true) }
            BotaoLargo(tr("Agora não"), secundario = true) { Feedback.responderQueda(mandar = false) }
        }
    }
}

/** O cartão do Início, uma vez só, depois de uma semana de uso. */
@Composable
fun CartaoOpiniao() {
    Column(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x3).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).padding(Tokens.x4)
    ) {
        Texto(tr("Você já usa o Audiophile há uma semana"), Tokens.tipoHeadline, linhas = 2)
        Spacer(Modifier.height(Tokens.x1))
        Texto(
            tr("O que está funcionando e o que atrapalha? Dois minutos da sua opinião valem mais do que qualquer teste que eu consiga fazer sozinho."),
            Tokens.tipoCallout,
            cores.textMuted,
            linhas = 8,
        )
        Spacer(Modifier.height(Tokens.x3))
        Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
            Chip(tr("Dar opinião"), true) {
                Feedback.cartaoVisto()
                Feedback.tipo = TipoRelato.OPINIAO
                Ui.abrirFeedback()
            }
            Chip(tr("Agora não"), false) { Feedback.cartaoVisto() }
        }
    }
}
