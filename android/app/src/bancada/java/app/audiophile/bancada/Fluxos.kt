package app.audiophile.bancada

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.media3.common.util.UnstableApi
import app.audiophile.estado
import app.audiophile.ui.Aba
import app.audiophile.ui.Alvo
import app.audiophile.ui.Tela
import app.audiophile.ui.Ui
import kotlin.random.Random

/** O que tem começo, meio e fim, e um resultado certo a conferir. */
@UnstableApi
object Fluxos {
    val todos: Map<String, (Motor) -> Unit> = linkedMapOf(
        "tocar_album" to ::tocarAlbum,
        "tocar_da_lista" to ::tocarDaLista,
        "embaralhar_e_voltar" to ::embaralharEVoltar,
        "limpar_embaralhada" to ::limparEmbaralhada,
        "fila_sorteada" to ::filaSorteada,
        "fila_na_mao" to ::filaNaMao,
        "playlist_inteira" to ::playlistInteira,
        "fila_inteira" to ::filaInteira,
        "pular_na_musica" to ::pularNaMusica,
        "amar" to ::amar,
        "busca" to ::busca,
        "volta_da_busca" to ::voltaDaBusca,
        "voltar_da_pilha" to ::voltarDaPilha,
        "girar_no_player" to ::girarNoPlayer,
    )

    private fun exigir(sim: Boolean, m: () -> String) {
        if (!sim) throw Falhou(m())
    }

    private fun fila(m: Motor) = m.p.naTela { estado.tocador.caminhos.toList() }

    private fun atual(m: Motor) = m.p.naTela { estado.tocador.caminhos.getOrNull(estado.tocador.pos) }

    private fun comecar(m: Motor) {
        m.p.naTela {
            Lugares.zerar(m.nav)
            // o caso de antes pode ter deixado o embaralhar ligado, e o app o mantém de propósito
            if (estado.tocador.embaralhado) estado.tocador.alternarEmbaralhar()
        }
        m.assentar(1_500)
        // o aviso do caso de antes sai sozinho
        ate(m) { m.p.naTela { Ui.aviso == null } }
    }

    /** Espera acontecer: 3 s do relógio do app e, se a máquina está cheia, até 10 s do relógio de verdade (a busca corre fora da tela). */
    private fun ate(m: Motor, pronto: () -> Boolean): Boolean {
        val fim = System.nanoTime() + 10_000_000_000
        var i = 0
        while (i < 30 || System.nanoTime() < fim) {
            m.p.ocupado()
            m.p.andar(100)
            if (pronto()) return true
            i++
        }
        return false
    }

    /** As faixas que estão no aparelho: as outras precisam do PC. */
    private fun daqui(m: Motor, n: Int): List<String> = m.p.naTela { estado.colecao!!.faixas.filter { estado.streaming.noCelular(it) }.map { it.caminho } }.take(n).also { exigir(it.size == n) { "só há ${it.size} faixas no aparelho" } }

    private fun tocarAlbum(m: Motor) {
        comecar(m)
        val (a, certo) = m.p.naTela {
            val c = estado.colecao!!
            val a = c.albuns.indices.first { i -> c.albuns[i].faixas.size > 3 && c.albuns[i].faixas.all { estado.streaming.noCelular(c.faixas[it.toInt()]) } }
            a to c.albuns[a].faixas.map { c.faixas[it.toInt()].caminho }
        }
        m.p.naTela { m.nav.abrir(Tela.Album(estado.colecao!!, a)) }
        m.assentar()
        m.tocarEm("Tocar")
        m.assentar()
        exigir(fila(m) == certo) { "a fila não é o álbum na ordem: ${fila(m).size} de ${certo.size}" }
        exigir(m.p.naTela { estado.tocador.pos } == 0) { "não começou da primeira" }
        exigir(m.p.naTela { estado.tocador.player.playWhenReady }) { "tocar não tocou" }
    }

    private fun tocarDaLista(m: Motor) {
        comecar(m)
        val v = daqui(m, 8)
        m.p.naTela { estado.tocador.tocarCaminhos(v, 5, false) }
        m.assentar()
        exigir(fila(m) == v && atual(m) == v[5]) { "tocar da sexta não começou na sexta" }
        m.p.naTela { Ui.player = true }
        m.assentar()
        m.tocarEm("Próxima")
        m.assentar()
        exigir(atual(m) == v[6]) { "a próxima de 6 não é a 7" }
        m.tocarEm("Anterior")
        m.assentar()
        exigir(atual(m) == v[5]) { "anterior não voltou para a 6" }
    }

    private fun embaralharEVoltar(m: Motor) {
        comecar(m)
        val v = daqui(m, 12)
        m.p.naTela { estado.tocador.tocarCaminhos(v, 4, false); Ui.player = true }
        m.assentar()
        m.tocarEm("Embaralhar")
        m.assentar()
        exigir(atual(m) == v[4]) { "embaralhar trocou a faixa que tocava" }
        exigir(fila(m).sorted() == v.sorted()) { "embaralhar mudou o que está na fila: ${fila(m).size} de ${v.size}" }
        m.tocarEm("Desembaralhar")
        m.assentar()
        exigir(fila(m) == v) { "desembaralhar não devolveu a ordem" }
        exigir(atual(m) == v[4]) { "desembaralhar trocou a faixa que tocava" }
    }

    private fun limparEmbaralhada(m: Motor) {
        comecar(m)
        val v = daqui(m, 10)
        m.p.naTela { estado.tocador.tocarCaminhos(v, 2, false) }
        m.assentar()
        m.p.naTela { estado.tocador.alternarEmbaralhar() }
        m.assentar()
        exigir(m.p.naTela { estado.tocador.embaralhado }) { "embaralhar não embaralhou" }
        m.p.naTela { estado.tocador.limparASeguir() }
        m.assentar()
        val antes = fila(m)
        m.p.naTela { estado.tocador.alternarEmbaralhar() }
        m.assentar()
        exigir(fila(m).sorted() == antes.sorted()) { "o que se limpou da fila voltou ao desembaralhar: ${antes.size} viraram ${fila(m).size}" }
    }

    /** Muitas mudanças na fila, comparadas com um modelo simples: o que está nela, e a faixa de agora. */
    private fun filaSorteada(m: Motor) {
        val v = daqui(m, 20)
        for (semente in 1..40) {
            comecar(m)
            val r = Random(semente)
            val t = estado.tocador
            m.p.naTela { if (t.embaralhado) t.alternarEmbaralhar(); t.tocarCaminhos(v.take(8), r.nextInt(8), false) }
            m.p.andar(50)
            val certo = v.take(8).toMutableList()
            val fez = StringBuilder()
            repeat(25) {
                val agora = atual(m)
                val n = fila(m).size
                var fica = true
                m.p.naTela {
                    when (r.nextInt(7)) {
                        0 -> { val x = List(1 + r.nextInt(3)) { v[r.nextInt(v.size)] }; t.aSeguir(x); certo += x; fez.append(" aSeguir${x.size}") }
                        1 -> { val x = List(1 + r.nextInt(3)) { v[r.nextInt(v.size)] }; t.naFila(x); certo += x; fez.append(" naFila${x.size}") }
                        2 -> if (n > 1) { val k = r.nextInt(n); if (k == t.pos) fica = false; certo.remove(t.caminhos[k]); t.tirar(k); fez.append(" tirar$k") }
                        3 -> { val (a, b) = r.nextInt(n) to r.nextInt(n); t.mover(a, b); fez.append(" mover$a>$b") }
                        4, 5 -> { t.alternarEmbaralhar(); fez.append(if (t.embaralhado) " embaralhar" else " desembaralhar") }
                        else -> if (r.nextInt(3) == 0) { t.caminhos.drop(t.pos + 1).forEach { certo.remove(it) }; t.limparASeguir(); fez.append(" limpar") }
                    }
                }
                m.p.andar(20)
                exigir(fila(m).sorted() == certo.sorted()) { "a fila tem ${fila(m).size} e devia ter ${certo.size}; semente $semente:$fez" }
                exigir(!fica || atual(m) == agora) { "a faixa de agora mudou sozinha; semente $semente:$fez" }
            }
        }
    }

    private fun filaNaMao(m: Motor) {
        comecar(m)
        val v = daqui(m, 6)
        m.p.naTela { estado.tocador.tocarCaminhos(v, 0, false); Ui.fila = true }
        m.assentar()
        exigir(m.p.naTela { Ui.fila }) { "a fila não abriu" }
        m.voltar()
        exigir(!m.p.naTela { Ui.fila }) { "voltar não fechou a fila" }
        exigir(fila(m) == v) { "abrir e fechar a fila mudou a fila" }
    }

    private fun esperar(m: Motor, o: String, f: () -> Boolean) {
        repeat(60) {
            if (m.p.naTela(f)) return
            m.p.ocupado()
            m.p.andar(50)
        }
        throw Falhou(o)
    }

    private fun playlistInteira(m: Motor) {
        comecar(m)
        val v = daqui(m, 3)
        val nome = "Bancada ${System.nanoTime() % 100000} 'aspas' 🦦"
        m.p.naTela { Ui.paraPlaylist = v }
        m.assentar()
        m.tocarEm("Nova playlist")
        m.assentar()
        m.escreverEm("Nome da playlist", nome)
        m.assentar()
        m.tocarEm("Criar")
        esperar(m, "a playlist não foi criada") { estado.playlists.any { it.nome == nome } }
        val id = m.p.naTela { estado.playlists.first { it.nome == nome } }.id
        esperar(m, "a playlist nasceu sem as faixas, ou fora da ordem") { estado.playlists.first { it.id == id }.faixas == v }
        m.p.naTela { Ui.paraPlaylist = null; m.nav.abrir(Tela.Playlist(id)) }
        m.assentar()
        exigir(m.naTela(nome)) { "a tela da playlist não mostra o nome dela" }
        m.p.naTela { estado.playlist { b -> b.apagarPlaylist(id); null } }
        esperar(m, "a playlist apagada continua na lista") { estado.playlists.none { it.id == id } }
        m.assentar()
    }

    /** Tocar tudo o que há no aparelho e limpar pela tela: nenhuma ação pode prender a tela, por maior que seja a fila. */
    private fun filaInteira(m: Motor) {
        comecar(m)
        val todas = m.p.naTela { estado.colecao!!.faixas.filter { estado.streaming.noCelular(it) }.map { it.caminho } }
        fun semPrender(o: String, f: () -> Unit) {
            val t = System.nanoTime()
            f()
            val ms = (System.nanoTime() - t) / 1_000_000
            exigir(ms < 5_000) { "$o prendeu a tela por $ms ms com ${todas.size} faixas" }
        }
        semPrender("tocar tudo") { m.p.naTela { estado.tocador.tocarCaminhos(todas, 0, false) } }
        m.assentar()
        m.p.naTela { Ui.player = true; Ui.fila = true }
        m.assentar()
        semPrender("limpar a fila") { m.tocarEm("Limpar") }
        m.assentar()
        exigir(fila(m).size == 1) { "limpar deixou ${fila(m).size} de ${todas.size}" }
    }

    /** Pular na barra de tempo: a mesma faixa, a mesma fila, noutro ponto. */
    private fun pularNaMusica(m: Motor) {
        comecar(m)
        val v = daqui(m, 6)
        m.p.naTela { estado.tocador.tocarCaminhos(v, 1, false); Ui.player = true }
        m.assentar()
        ate(m) { m.p.naTela { estado.tocador.durMs > 0 } }
        m.p.naTela { if (estado.tocador.tocando) estado.tocador.alternar() }
        val q = m.assentar()
        val barra = q.pecas.firstOrNull { it.desliza && it.rotulo.startsWith(app.audiophile.tr("Posição na música")) } ?: throw Falhou("não há a barra de tempo")
        val y = barra.area.center.y
        val pontos = listOf(0.6f, 0.2f)
        for (k in pontos) {
            m.arrastar(q.janela, Offset(barra.area.left + barra.area.width * 0.4f, y), Offset(barra.area.left + barra.area.width * k, y), segura = true)
            m.assentar()
            val (pos, dur) = m.p.naTela { estado.tocador.player.currentPosition to estado.tocador.durMs }
            exigir(kotlin.math.abs(pos - dur * k) < dur * 0.05f + 500) { "pulei para ${(k * 100).toInt()}% de $dur ms e estou em $pos" }
            exigir(fila(m) == v && atual(m) == v[1]) { "pular na música mexeu na fila: ${v.size} viraram ${fila(m).size}" }
        }
    }

    private fun amar(m: Motor) {
        comecar(m)
        val c = daqui(m, 1)[0]
        fun amada() = estado.colecao!!.let { it.faixas[it.porCaminho.getValue(c)].amada }
        val antes = m.p.naTela { amada() }
        m.p.naTela { estado.tocador.tocarCaminhos(listOf(c), 0, false); Ui.player = true }
        m.assentar()
        m.tocarEm(if (antes) "Tirar das amadas" else "Amar")
        esperar(m, "o coração não mudou") { amada() != antes }
        // a tela muda antes de guardar: conta o que ficou guardado, que é o que a pessoa reencontra ao reabrir
        esperar(m, "o coração mudou na tela e não ficou guardado") { estado.bib!!.colecao().faixas.first { it.caminho == c }.amada != antes }
        m.assentar()
        m.tocarEm(if (antes) "Amar" else "Tirar das amadas")
        esperar(m, "o coração não voltou") { amada() == antes }
    }

    private fun busca(m: Motor) {
        comecar(m)
        m.p.naTela { m.nav.ir(Aba.Buscar) }
        m.assentar()
        // sem acento, maiúscula trocada, outra escrita: tudo tem de achar
        for ((termo, acha) in listOf("agata nandu" to "Ágata Ñandú", "LONTRA azul" to "Lontra Azul", "カワウソ" to "カワウソ", "قطة" to "قطة", "ecole decomposee" to "école décomposée")) {
            m.escreverEm("Buscar na biblioteca", termo)
            // a aba escolhida (Álbuns, Artistas…) fica de uma busca para a outra; o caso de antes pode ter deixado uma
            if (termo == "agata nandu") {
                ate(m) { m.naTela(app.audiophile.tr("Tudo")) }
                m.tocarEm("Tudo")
            }
            exigir(ate(m) { m.naTela(acha) }) { "“$termo” não achou “$acha”" }
        }
        m.escreverEm("Buscar na biblioteca", "zzzz nada disso existe")
        ate(m) { !m.naTela("Lontra Azul") }
        exigir(!m.naTela("Lontra Azul")) { "a busca sem resultado ainda mostra o resultado de antes" }
    }

    /** Abrir um resultado e voltar: a lista é a mesma, no mesmo ponto, desde o primeiro instante. */
    private fun voltaDaBusca(m: Motor) {
        comecar(m)
        m.p.naTela { m.nav.ir(Aba.Buscar) }
        m.assentar()
        m.escreverEm("Buscar na biblioteca", "lontra azul")
        ate(m) { m.naTela("Melhor resultado") }
        val q = m.assentar()
        m.descer(q)
        val antes = m.assentar().escritos.map { it.texto }
        m.p.naTela { m.nav.abrir(Tela.Album(estado.colecao!!, 0)) }
        m.assentar()
        m.voltar()
        m.p.andar(32)
        exigir(!m.naTela("Gêneros")) { "ao voltar, os resultados sumiram por um instante" }
        val depois = m.assentar().escritos.map { it.texto }
        exigir(antes.toSet() == depois.toSet()) { "ao voltar, a lista está em outro ponto: ${(antes - depois.toSet()).take(3)} → ${(depois - antes.toSet()).take(3)}" }
        m.escreverEm("Buscar na biblioteca", "")
    }

    private fun voltarDaPilha(m: Motor) {
        comecar(m)
        m.p.naTela {
            val c = estado.colecao!!
            m.nav.abrir(Tela.Artista(c, 0))
            m.nav.abrir(Tela.Album(c, 1))
            m.nav.abrir(Tela.Faixa(c, 2))
            Ui.acoes = Alvo.Faixa(c.faixas[2].caminho)
        }
        m.assentar()
        m.voltar()
        exigir(m.p.naTela { Ui.acoes == null && m.nav.topo is Tela.Faixa }) { "voltar devia fechar só a folha" }
        m.voltar()
        exigir(m.p.naTela { m.nav.topo is Tela.Album }) { "voltar da faixa devia ir ao álbum" }
        m.voltar()
        exigir(m.p.naTela { m.nav.topo is Tela.Artista }) { "voltar do álbum devia ir ao artista" }
        m.voltar()
        exigir(m.p.naTela { m.nav.topo == Tela.Raiz }) { "voltar do artista devia ir ao Início" }
    }

    private fun girarNoPlayer(m: Motor) {
        comecar(m)
        val v = daqui(m, 6)
        m.p.naTela { estado.tocador.tocarCaminhos(v, 2, false); Ui.player = true }
        m.assentar()
        m.p.girar()
        m.conferirAgora()
        exigir(fila(m) == v && atual(m) == v[2]) { "girar mexeu na fila" }
        exigir(m.p.naTela { Ui.player }) { "girar fechou o player" }
        m.p.girar()
        m.conferirAgora()
    }
}

/** Acha uma peça pelo que ela diz. */
@UnstableApi
fun Motor.tocarEm(emPortugues: String) {
    val rotulo = app.audiophile.tr(emPortugues)
    // numa tela pequena ou com a letra grande, o botão pode estar mais abaixo
    lateinit var q: Quadro
    var i = -1
    for (vez in 0 until 6) {
        q = olhar()
        i = q.pecas.indexOfFirst { it.clica && it.rotulo.equals(rotulo, true) }.takeIf { it >= 0 } ?: q.pecas.indexOfFirst { it.clica && it.rotulo.startsWith(rotulo, true) }
        if (i >= 0 && q.pecas[i].area.height > 12 * q.densidade || !descer(q)) break
    }
    // ou acima: a tela volta rolada de onde estava
    for (vez in 0 until 8) {
        if (i >= 0 || !descer(q, paraCima = true)) break
        q = olhar()
        i = q.pecas.indexOfFirst { it.clica && it.rotulo.equals(rotulo, true) }
    }
    if (i < 0) throw Falhou("não há “$rotulo” para tocar; há ${q.pecas.filter { it.clica }.joinToString(" | ") { it.rotulo.take(20) }.take(400)}")
    tocarPeca(q, q.pecas[i])
}

@UnstableApi
fun Motor.escreverEm(emPortugues: String, texto: String) {
    val rotulo = app.audiophile.tr(emPortugues)
    val x = olhar().pecas.firstOrNull { it.escreve && it.rotulo.startsWith(rotulo, true) } ?: throw Falhou("não há o campo “$rotulo”")
    p.naTela { x.no.config.getOrNull(SemanticsActions.SetText)?.action?.invoke(AnnotatedString(texto)) }
}

@UnstableApi
fun Motor.naTela(texto: String): Boolean {
    // o mesmo nome pode vir com o acento junto ou separado da letra
    fun igual(s: String) = java.text.Normalizer.normalize(s, java.text.Normalizer.Form.NFC)
    val t = igual(texto)
    return olhar().let { q -> q.escritos.any { t in igual(it.texto) } || q.pecas.any { !it.escreve && t in igual(it.rotulo) } }
}
