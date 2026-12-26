package app.audiophile.ui

import android.content.Intent
import android.os.Process
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.audiophile.MigracaoAuxio
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.cores
import app.audiophile.tr
import app.audiophile.trf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.ImportacaoAuxio
import uniffi.audiophile_nucleo.ItemImportado

/**
 * R8.5: trazer o que o Auxio Plus guardou (estatísticas, playlists e configurações) a partir do backup
 * dele (Configurações › Backup › Exportar, no Auxio Plus). Primeiro mostra o que vai acontecer;
 * importar guarda um ponto de volta, e "Desfazer" devolve tudo.
 */
@Composable
fun TelaImportarAuxio(nav: Navegacao, pad: PaddingValues) {
    val ctx = LocalContext.current
    val escopo = rememberCoroutineScope()
    var texto by remember { mutableStateOf<String?>(null) }
    var simulacao by remember { mutableStateOf<ImportacaoAuxio?>(null) }
    var plano by remember { mutableStateOf<MigracaoAuxio.Plano?>(null) }
    var feito by remember { mutableStateOf<List<ItemImportado>?>(null) }
    var trabalhando by remember { mutableStateOf(false) }
    var erro by remember { mutableStateOf<String?>(null) }
    var podeDesfazer by remember { mutableStateOf(MigracaoAuxio.podeDesfazer(ctx) || estado.bib?.podeDesfazerAuxio() == true) }

    val escolher =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
            val b = estado.bib ?: return@rememberLauncherForActivityResult
            if (uri == null) return@rememberLauncherForActivityResult
            trabalhando = true
            erro = null
            feito = null
            escopo.launch {
                val r =
                    withContext(Dispatchers.IO) {
                        runCatching {
                            val t = ctx.contentResolver.openInputStream(uri)!!.use { it.readBytes().toString(Charsets.UTF_8) }
                            t to b.importarBackupAuxio(t, true)
                        }
                    }
                trabalhando = false
                r.onSuccess { (t, s) ->
                    texto = t
                    simulacao = s
                    plano = MigracaoAuxio.planejar(s.configuracoes, estado.prefs)
                }.onFailure { erro = it.message ?: tr("Não deu para ler o arquivo") }
            }
        }

    fun importar() {
        val b = estado.bib ?: return
        val t = texto ?: return
        val pl = plano ?: return
        trabalhando = true
        escopo.launch {
            val r = withContext(Dispatchers.IO) { runCatching { b.importarBackupAuxio(t, false) } }
            r.onSuccess { s ->
                if (pl.aplicar.isNotEmpty()) {
                    MigracaoAuxio.guardarAntes(ctx)
                    pl.aplicar.forEach { it() }
                    estado.configurar()
                }
                estado.recarregar()
                estado.recarregarPlaylists()
                feito = s.itens + pl.itens
                simulacao = null
                podeDesfazer = true
                Ui.avisar(tr("Backup do Auxio importado"))
            }.onFailure { erro = it.message }
            trabalhando = false
        }
    }

    fun desfazer() {
        Ui.confirmar =
            Triple(tr("Desfazer a importação do Auxio?"), tr("Estatísticas, playlists e configurações voltam a ser como antes. O app recomeça.")) {
                escopo.launch {
                    withContext(Dispatchers.IO) { runCatching { if (estado.bib?.podeDesfazerAuxio() == true) estado.bib?.desfazerImportacaoAuxio() } }
                    MigracaoAuxio.desfazer(ctx)
                    // recomeçar: as preferências e a coleção são relidas do zero
                    ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)?.let {
                        it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
                        ctx.startActivity(it)
                    }
                    Process.killProcess(Process.myPid())
                }
            }
    }

    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(56.dp).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(tr("Trazer do Auxio Plus"), Tokens.tipoHeadline)
            }
        }
        item(key = "explica") {
            Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) {
                Texto(
                    tr("No Auxio Plus, abra Configurações › Backup › Exportar backup. Depois escolha o arquivo aqui: primeiro você vê o que vai acontecer, e nada muda até tocar em Importar."),
                    Tokens.tipoBody,
                    cores.textMuted,
                    linhas = 6,
                )
                Spacer(Modifier.height(Tokens.x4))
                BotaoGrande(Icones.folderOpen, tr("Escolher o arquivo do backup"), simulacao == null && feito == null) {
                    escolher.launch(arrayOf("application/json", "application/octet-stream", "*/*"))
                }
                if (trabalhando) Texto(tr("Lendo as músicas e casando com o backup…"), Tokens.tipoCallout, cores.textMuted, modifier = Modifier.padding(top = Tokens.x3))
                erro?.let { Texto(it, Tokens.tipoCallout, Tokens.tomError, linhas = 3, modifier = Modifier.padding(top = Tokens.x3)) }
            }
        }
        simulacao?.let { s ->
            val pl = plano
            item(key = "resumo") {
                Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) {
                    Texto(trf("Backup do Auxio Plus {v}", "v" to s.versao), Tokens.tipoTitle2)
                    Texto(
                        trf(
                            "{a} músicas com estatísticas achadas, {n} que não estão aqui; {p} playlists novas; {c} configurações",
                            "a" to s.achadas, "n" to s.naoAchadas, "p" to s.playlistsNovas, "c" to (pl?.aplicar?.size ?: 0),
                        ),
                        Tokens.tipoCallout,
                        cores.textMuted,
                        linhas = 3,
                    )
                    if (s.jaImportadoEm != null) Texto(tr("As estatísticas já foram trazidas antes: não somam de novo."), Tokens.tipoCallout, Tokens.tomWarn, linhas = 2)
                    Spacer(Modifier.height(Tokens.x3))
                    BotaoGrande(Icones.download, tr("Importar"), true) { importar() }
                }
            }
            relatorio(s.itens + (pl?.itens ?: emptyList()))
        }
        feito?.let { f ->
            item(key = "feito") { Texto(tr("Importado. O que veio e o que ficou:"), Tokens.tipoTitle2, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) }
            relatorio(f)
        }
        if (podeDesfazer) {
            item(key = "desfazer") {
                Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x4)) {
                    BotaoGrande(Icones.rotateCcw, tr("Desfazer a importação"), false) { desfazer() }
                }
            }
        }
    }
}

private fun estadoRotulo(e: String) =
    when (e) {
        "importado" -> tr("importado")
        "juntado" -> tr("juntado")
        "ja_tinha" -> tr("já tinha")
        "descartado" -> tr("não vem")
        else -> tr("falhou")
    }

private fun areaRotulo(a: String) =
    when (a) {
        "estatisticas" -> tr("Estatísticas")
        "playlists" -> tr("Playlists")
        "configuracoes" -> tr("Configurações")
        else -> tr("Backup")
    }

private fun androidx.compose.foundation.lazy.LazyListScope.relatorio(itens: List<ItemImportado>) {
    for ((area, lista) in itens.groupBy { it.area }) {
        item(key = "a-$area-${lista.size}") {
            Texto(trf("{area} ({n})", "area" to areaRotulo(area), "n" to lista.size), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x4, bottom = Tokens.x1))
        }
        // duas playlists do Auxio podem ter o mesmo nome
        itemsIndexed(lista.sortedBy { it.estado != "importado" && it.estado != "juntado" }, key = { n, _ -> "i-$area-$n" }) { _, i ->
            Row(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4, vertical = Tokens.x1), verticalAlignment = Alignment.Top) {
                val (icone, cor) =
                    when (i.estado) {
                        "importado", "juntado" -> Icones.circleCheck to Tokens.tomOk
                        "ja_tinha" -> Icones.check to cores.textMuted
                        "descartado" -> Icones.x to cores.textFaint
                        else -> Icones.circleAlert to Tokens.tomError
                    }
                Icon(icone, null, Modifier.size(18.dp).padding(top = 2.dp), tint = cor)
                Spacer(Modifier.width(Tokens.x3))
                Column(Modifier.weight(1f)) {
                    Texto("${estadoRotulo(i.estado)} · ${i.nome}", Tokens.tipoCallout, linhas = 2)
                    if (i.detalhe.isNotEmpty()) Texto(i.detalhe, Tokens.tipoCaption, cores.textMuted, linhas = 3)
                }
            }
        }
    }
}
