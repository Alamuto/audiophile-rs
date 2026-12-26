package app.audiophile.ui

import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.snapshotFlow
import app.audiophile.AcaoNaTarefa
import app.audiophile.Campo
import app.audiophile.Dado
import app.audiophile.Registro
import app.audiophile.Sistema
import app.audiophile.cod
import app.audiophile.vale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.distinctUntilChanged

// Os únicos caminhos entre o dedo e o app: quem usa estes já registra (a checagem recusa os do Compose direto).

/** As folhas abertas, na ordem. */
val folhas = androidx.compose.runtime.mutableStateListOf<String>()

/** A tela de agora e o que está por cima dela, de baixo para cima: `Album+Player+Acoes_Faixa`. */
fun onde(): Dado {
    val s = StringBuilder(Ui.nav?.let { nomeDaTela(it.topo, it.aba) } ?: "Nenhuma")
    if (Ui.player) s.append("+Player")
    if (Ui.letra) s.append("+Letra")
    folhas.forEach { s.append('+').append(it) }
    if (Ui.detalhes != null) s.append("+Detalhes")
    if (Ui.texto != null) s.append("+PedeTexto")
    if (Ui.confirmar != null) s.append("+Confirma")
    return Dado("f", s.toString())
}

/** O que uma tela mostra, sem dizer qual é: o código do álbum, do artista ou da playlist. */
fun alvoDaTela(t: Tela): Dado? =
    when (t) {
        is Tela.Album -> alvoAlbum(t.qual)
        is Tela.Artista -> cod("artista", t.nome)
        is Tela.Faixa -> cod("faixa", t.caminho)
        is Tela.Genero -> cod("genero", t.nome)
        is Tela.Playlist -> cod("playlist", app.audiophile.estado.playlists.firstOrNull { it.id == t.id }?.nome ?: t.id.toString())
        is Tela.Pedido -> cod("pedido", t.id)
        is Tela.Faltando -> cod("artista", t.artista)
        is Tela.EscolhaAlbum -> cod("album", t.pasta)
        is Tela.Categoria -> Dado("f", t.chave)
        else -> null
    }

fun alvoAlbum(q: app.audiophile.QualAlbum) = cod("album", "${q.titulo}\n${q.artista}")

/** Uma ação da pessoa num botão, numa linha ou num cartão. */
fun tocou(nome: String, rotulo: String?, alvo: Dado?, f: () -> Unit) {
    val campos = mutableListOf<Campo>("tela" vale onde(), "botao" vale Registro.daTela(rotulo))
    if (alvo != null) campos += "alvo" vale alvo
    // registro-direto: o nome vem escrito de quem chama
    Registro.acao(nome, *campos.toTypedArray()) { f() }
}

/** O que um gesto fez (arrastar, deslizar, tocar numa barra). */
// registro-direto: idem
fun gesto(nome: String, vararg campos: Campo, f: () -> Unit) = Registro.acao(nome, "tela" vale onde(), *campos) { f() }

@Composable
fun AoVoltar(ativo: Boolean = true, acao: () -> Unit) = BackHandler(ativo) { gesto("toque.voltar") { acao() } }

/** O escopo de uma tela: as tarefas dela continuam a ação que as começou. */
@Composable
fun escopoDaTela(): CoroutineScope = rememberCoroutineScope { AcaoNaTarefa() }

/** Cada mudança de tela, folha ou diálogo, venha de onde vier. */
@Composable
fun AnotarTelas() {
    LaunchedEffect(Unit) {
        snapshotFlow { onde() to Ui.nav?.topo?.let(::alvoDaTela) }
            .distinctUntilChanged { a, b -> a.first.igual(b.first) && (a.second?.igual(b.second) ?: (b.second == null)) }
            .collect { (tela, alvo) ->
                if (alvo == null) Registro.i("tela.mudou", "para" vale tela) else Registro.i("tela.mudou", "para" vale tela, "alvo" vale alvo)
                Sistema.momento()
            }
    }
}
