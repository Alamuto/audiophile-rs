package app.audiophile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.audiophile.Atualizador
import app.audiophile.Atualizador.Situacao
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tr
import app.audiophile.trf

/** O cartão do Início aparece com versão nova, enquanto ela baixa e se der errado. */
fun mostrarAvisoAtualizacao(): Boolean =
    when (Atualizador.situacao) {
        is Situacao.Disponivel, is Situacao.Baixando, is Situacao.Instalando, is Situacao.Falhou -> true
        else -> false
    }

/** 1.0.1: o cartão do Início quando há versão nova (e enquanto ela baixa). */
@Composable
fun AvisoAtualizacao() {
    val s = Atualizador.situacao
    val v =
        when (s) {
            is Situacao.Disponivel -> s.v
            is Situacao.Baixando -> s.v
            is Situacao.Instalando -> s.v
            is Situacao.Falhou -> null
            else -> return
        }
    val ctx = LocalContext.current
    Row(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioMedium))
            .background(cores.surfaceOverlay).padding(Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icones.download, null, Modifier.size(24.dp), tint = acento)
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(if (v != null) trf("Versão {v} disponível", "v" to v.nome) else tr("Atualizações"), Tokens.tipoBody, peso = 600)
            val sub =
                when (s) {
                    is Situacao.Baixando -> trf("Baixando {v}… {p}%", "v" to s.v.nome, "p" to (s.frac * 100).toInt())
                    is Situacao.Instalando -> tr("Conferido. O Android vai pedir para instalar.")
                    is Situacao.Falhou -> trf("Não deu: {m}", "m" to s.motivo)
                    else -> tr("Baixa do GitHub do Audiophile, confere e instala por cima")
                }
            Texto(sub, Tokens.tipoCaption, cores.textMuted, linhas = 2, numeros = true)
            if (s is Situacao.Baixando) {
                Spacer(Modifier.height(Tokens.x2))
                Box(Modifier.fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(cores.surfaceRaised)) {
                    Box(Modifier.fillMaxWidth(s.frac).height(3.dp).background(acento))
                }
            }
        }
        Spacer(Modifier.width(Tokens.x2))
        when (s) {
            is Situacao.Disponivel -> BotaoPequeno(tr("Atualizar")) { Atualizador.iniciar(ctx, s.v) }
            is Situacao.Falhou -> BotaoPequeno(tr("Procurar agora")) { Atualizador.iniciarProcura(ctx) }
            else -> {}
        }
    }
}

/** O estado do atualizador nas configurações, com o botão que cabe agora. */
@Composable
fun EstadoAtualizacao() {
    val ctx = LocalContext.current
    val s = Atualizador.situacao
    val instalada = Atualizador.versaoInstalada(ctx)
    Column(Modifier.fillMaxWidth().padding(Tokens.x4), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
        Texto(trf("Instalada: {v}", "v" to instalada), Tokens.tipoBody)
        val linha =
            when (s) {
                Situacao.Parado -> tr("Procura no GitHub do Audiophile, o mesmo lugar das versões do PC.")
                Situacao.Procurando -> tr("Procurando…")
                Situacao.EmDia -> tr("Você está na versão mais nova.")
                is Situacao.Disponivel -> trf("Versão {v} disponível.", "v" to s.v.nome)
                is Situacao.Baixando -> trf("Baixando {v}… {p}%", "v" to s.v.nome, "p" to (s.frac * 100).toInt())
                is Situacao.Instalando -> tr("Conferido. O Android vai pedir para instalar.")
                is Situacao.Falhou -> trf("Não deu: {m}", "m" to s.motivo)
            }
        Texto(linha, Tokens.tipoCaption, if (s is Situacao.Falhou) cores.textMuted else cores.textMuted, linhas = 3, numeros = true)
        if (s is Situacao.Baixando) {
            Box(Modifier.fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(cores.surfaceOverlay)) {
                Box(Modifier.fillMaxWidth(s.frac).height(3.dp).background(acento))
            }
        }
        if (s is Situacao.Disponivel && s.v.notas.isNotBlank()) Texto(s.v.notas.take(600), Tokens.tipoCaption, cores.textFaint, linhas = 8)
        Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
            when (s) {
                is Situacao.Disponivel -> BotaoPequeno(tr("Baixar e instalar")) { Atualizador.iniciar(ctx, s.v) }
                is Situacao.Baixando, is Situacao.Instalando, Situacao.Procurando -> {}
                else -> BotaoPequeno(tr("Procurar agora")) { Atualizador.iniciarProcura(ctx) }
            }
        }
    }
}

@Composable
internal fun BotaoPequeno(rotulo: String, acao: () -> Unit) {
    Box(
        Modifier.height(comLetra(40.dp)).clip(RoundedCornerShape(Tokens.raioPill)).background(cores.text).toque(rotulo = rotulo, acao = acao).padding(horizontal = Tokens.x5),
        contentAlignment = Alignment.Center,
    ) {
        Texto(rotulo, Tokens.tipoCallout, cores.bg, peso = 600)
    }
}
