package app.audiophile.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.audiophile.Idioma
import app.audiophile.estado
import app.audiophile.nomeIdioma
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tr
import app.audiophile.trf

/**
 * R7.12: a primeira execução guiada. Quatro passos curtos: idioma, acesso às músicas, os dados anônimos e o convite do
 * tutorial. Tudo pode
 * ser pulado e tudo fica depois em Configurações; aparece uma vez só.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun BoasVindas(nav: Navegacao, fechar: () -> Unit) {
    var passo by rememberSaveable { mutableIntStateOf(0) }
    var sentido by remember { mutableIntStateOf(1) }
    val ir = { n: Int ->
        sentido = if (n > passo) 1 else -1
        passo = n
    }
    AoVoltar { if (passo > 0) ir(passo - 1) else fechar() }
    Box(
        Modifier.fillMaxSize()
            .background(cores.bg)
            // engole os toques: nada atrás reage
            // registro-direto: só não deixa o toque passar para a tela de baixo
            .clickable(remember { MutableInteractionSource() }, null) {}
            .windowInsetsPadding(WindowInsets.safeDrawing)
            .padding(horizontal = Tokens.x6, vertical = Tokens.x6),
    ) {
        Column(Modifier.fillMaxSize()) {
            // os pontinhos do passo e o pular
            Row(Modifier.fillMaxWidth().height(comLetra(48.dp)), verticalAlignment = Alignment.CenterVertically) {
                for (i in 0..3) {
                    Box(
                        Modifier.padding(end = 6.dp)
                            .size(width = if (i == passo) 22.dp else 8.dp, height = 8.dp)
                            .clip(RoundedCornerShape(Tokens.raioPill))
                            .background(if (i == passo) acento else cores.peca)
                    )
                }
                Spacer(Modifier.weight(1f))
                Box(Modifier.clip(RoundedCornerShape(Tokens.raioPill)).toque(rotulo = tr("Pular")) { fechar() }.padding(horizontal = Tokens.x3, vertical = Tokens.x2)) {
                    Texto(tr("Pular"), Tokens.tipoCallout, cores.textMuted)
                }
            }
            AnimatedContent(
                targetState = passo,
                transitionSpec = {
                    (slideInHorizontally(Tokens.smooth()) { sentido * it / 4 } + fadeIn(tween(Tokens.msFade))) togetherWith
                        (slideOutHorizontally(Tokens.smooth()) { -sentido * it / 4 } + fadeOut(tween(Tokens.msFadeShort)))
                },
                modifier = Modifier.weight(1f).fillMaxWidth(),
                label = "boas-vindas",
            ) { p ->
                Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.Center) {
                    when (p) {
                        0 -> {
                            Cabeca(null, tr("Boas-vindas ao Audiophile"), tr("Um player para a sua música: o som sai como está no arquivo e as capas dão a cor. São quatro passos rápidos."))
                            Spacer(Modifier.height(Tokens.x6))
                            Texto(tr("IDIOMA"), Tokens.tipoMicro, cores.textFaint)
                            Spacer(Modifier.height(Tokens.x2))
                            val atual = estado.prefs.idioma
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(Tokens.x2), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                                for (k in listOf("sistema") + Idioma.oferecidos().map { it.first }) {
                                    Chip(nomeIdioma(k), atual == k || (k == "sistema" && atual.isBlank())) {
                                        estado.prefs.idioma = k
                                        Idioma.definir(k)
                                    }
                                }
                            }
                        }
                        1 -> {
                            Cabeca(Icones.music, tr("Sua música"), tr("O Audiophile toca os arquivos que estão no aparelho, na qualidade original, sem anúncios e sem internet. Deixe ele ler a pasta Música."))
                            Spacer(Modifier.height(Tokens.x6))
                            if (estado.permissao) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Icon(Icones.check, null, Modifier.size(20.dp), tint = acento)
                                    Spacer(Modifier.width(Tokens.x2))
                                    val n = estado.colecao?.faixas?.size ?: 0
                                    Texto(if (n > 0) trf("Acesso liberado · {n} faixas", "n" to n) else tr("Acesso liberado"), Tokens.tipoCallout, cores.text)
                                }
                                Spacer(Modifier.height(Tokens.x4))
                                Texto(tr("Vem do Auxio Plus? Traga as estatísticas, as playlists e as configurações pelo backup dele."), Tokens.tipoCaption, cores.textMuted, linhas = 3)
                                Spacer(Modifier.height(Tokens.x2))
                                Botao(tr("Trazer do Auxio Plus"), secundario = true) {
                                    fechar()
                                    nav.abrir(Tela.ImportarAuxio)
                                }
                            } else {
                                Botao(tr("Permitir acesso"), secundario = true) { estado.pedirPermissao() }
                            }
                        }
                        2 -> {
                            Cabeca(
                                Icones.megaphone,
                                tr("Um pedido"),
                                tr("Se o app cair, ele pode me mandar um relatório com os passos até o erro, sem seu nome, suas senhas, seus arquivos nem o que você digitou. Vem desligado. Se você puder ligar, me ajuda muito: a maior parte dos problemas nunca chega até mim, porque ninguém tem tempo de escrever."),
                            )
                            Spacer(Modifier.height(Tokens.x6))
                            Box(Modifier.clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised)) { ChaveDados() }
                        }
                        else -> {
                            Cabeca(
                                Icones.graduationCap,
                                tr("Tem o Audiophile no PC?"),
                                tr("No PC, abra Aparelhos e leia daqui o código que aparece lá: a coleção inteira dele passa a tocar neste celular."),
                            )
                        }
                    }
                }
            }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                if (passo > 0) {
                    Box(Modifier.clip(RoundedCornerShape(Tokens.raioPill)).toque(rotulo = tr("Voltar")) { ir(passo - 1) }.padding(horizontal = Tokens.x3, vertical = Tokens.x3)) {
                        Texto(tr("Voltar"), Tokens.tipoHeadline, cores.textMuted)
                    }
                }
                Spacer(Modifier.weight(1f))
                if (passo < 3) {
                    Botao(tr("Seguir")) { ir(passo + 1) }
                } else {
                    Box(
                        Modifier.clip(RoundedCornerShape(Tokens.raioPill)).toque(rotulo = tr("Não tenho")) {
                            app.audiophile.Guia.semPc()
                            fechar()
                        }.padding(horizontal = Tokens.x3, vertical = Tokens.x3),
                    ) {
                        Texto(tr("Não tenho"), Tokens.tipoCallout, cores.textMuted)
                    }
                    Spacer(Modifier.width(Tokens.x2))
                    // o leitor por cima do tutorial: pareou, volta direto ao passo seguinte (tocar)
                    Botao(tr("Ler o QR do PC")) {
                        fechar()
                        nav.ir(Aba.Voce)
                        nav.abrir(Tela.Guia)
                        nav.abrir(Tela.LerQr)
                    }
                }
            }
        }
    }
}

@Composable
private fun Cabeca(icone: ImageVector?, titulo: String, texto: String) {
    // sem ícone: a marca (Monograma âmbar), a mesma do PC
    if (icone == null) {
        androidx.compose.foundation.Image(androidx.compose.ui.res.painterResource(app.audiophile.R.drawable.marca), null, Modifier.size(40.dp))
    } else {
        Icon(icone, null, Modifier.size(40.dp), tint = acento)
    }
    Spacer(Modifier.height(Tokens.x4))
    Box(Modifier.semantics { heading() }) { Texto(titulo, Tokens.tipoTitle1, linhas = 2) }
    Spacer(Modifier.height(Tokens.x3))
    Texto(texto, Tokens.tipoCallout, cores.textMuted, linhas = 14)
}

@Composable
private fun Botao(rotulo: String, secundario: Boolean = false, acao: () -> Unit) {
    Box(
        Modifier.height(comLetra(48.dp))
            .clip(RoundedCornerShape(Tokens.raioPill))
            .background(if (secundario) cores.surfaceOverlay else cores.text)
            .toque(rotulo = rotulo, acao = acao)
            .padding(horizontal = Tokens.x6),
        contentAlignment = Alignment.Center,
    ) {
        Texto(rotulo, Tokens.tipoHeadline, if (secundario) cores.text else cores.bg)
    }
}
