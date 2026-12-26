package app.audiophile.ui

import app.audiophile.runCatching
import app.audiophile.trChave
import app.audiophile.trf
import app.audiophile.tr
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.VerticalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.OndaInfo

/** Quanto dura uma prévia antes de passar sozinha para a próxima. */
private const val PREVIA_MS = 30_000L

/** Nome da playlist das faixas salvas no Descobrir (a mesma do PC; sincroniza). */
val SALVOS = trChave("Salvos")

/**
 * Descobrir (R7.5): o feed vertical de prévias da sua coleção, uma faixa por tela, começando no trecho mais
 * forte. Arrastar para cima passa; a fila de antes volta quando você sai (a menos que toque a faixa inteira).
 */
@Composable
fun TelaDescobrir(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    val b = estado.bib ?: return
    var genero by remember { mutableStateOf<String?>(null) }
    var generos by remember { mutableStateOf(emptyList<String>()) }
    var feed by remember { mutableStateOf(emptyList<String>()) }
    val ondas = remember { mutableStateMapOf<String, OndaInfo?>() }
    val semente = remember { System.currentTimeMillis().toULong() }
    var inteira by remember { mutableStateOf(false) }
    var decorrido by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(Unit) { generos = withContext(Dispatchers.IO) { runCatching { b.generosDescobrir() }.getOrDefault(emptyList()) }.take(12) }
    // só o gênero refaz o feed: a coleção recarrega a cada "Amar" e o feed trocava debaixo do dedo
    LaunchedEffect(genero) {
        feed = withContext(Dispatchers.IO) { runCatching { b.descobrir(genero, semente, 60u, estado.prefs.faixasOcultas) }.getOrDefault(emptyList()) }
    }
    val pager = rememberPagerState { feed.size }
    LaunchedEffect(genero) { if (pager.currentPage != 0) pager.scrollToPage(0) }
    // cada página nova: analisa (se precisar), toca do clímax, prepara as duas seguintes e passa sozinha em 30 s
    LaunchedEffect(pager.currentPage, feed) {
        val f = feed.getOrNull(pager.currentPage)?.let { c.porCaminho[it] }?.let { c.faixas[it] } ?: return@LaunchedEffect
        val o = ondas[f.caminho] ?: withContext(Dispatchers.IO) { runCatching { b.onda(f.caminho) }.getOrNull() }.also { ondas[f.caminho] = it }
        val inicio = ((o?.climaxS ?: (f.duracaoMs.toDouble() / 1000 * 0.3)) * 1000).toLong()
        estado.tocador.previa(f.caminho, inicio)
        for (cm in feed.drop(pager.currentPage + 1).take(2)) {
            if (!ondas.containsKey(cm)) ondas[cm] = withContext(Dispatchers.IO) { runCatching { b.onda(cm) }.getOrNull() }
        }
        val t0 = System.currentTimeMillis()
        decorrido = 0f
        while (isActive && decorrido < 1f) {
            delay(100)
            if (estado.tocador.tocando) decorrido += 100f / PREVIA_MS
        }
        if (pager.currentPage + 1 < feed.size && System.currentTimeMillis() - t0 >= PREVIA_MS) pager.animateScrollToPage(pager.currentPage + 1)
    }
    DisposableEffect(Unit) { onDispose { estado.tocador.sairDaPrevia(devolver = !inteira) } }

    Box(Modifier.fillMaxSize().background(cores.bg)) {
        if (feed.isEmpty()) {
            Vazio(Icones.compass, tr("Nada para descobrir aqui"), tr("Escolha outro gênero ou traga mais música do PC."), null) {}
        } else {
            VerticalPager(pager, Modifier.fillMaxSize(), key = { feed[it] }) { pagina ->
                val fi = c.porCaminho[feed[pagina]] ?: return@VerticalPager
                CartaoDescobrir(c, fi, ondas[c.faixas[fi].caminho], if (pagina == pager.currentPage) decorrido else 0f, pad, nav) { inteira = true }
            }
        }
        // as fichas de gênero por cima
        LazyRow(
            Modifier.windowInsetsPadding(WindowInsets.statusBars).padding(top = Tokens.x2),
            contentPadding = PaddingValues(horizontal = Tokens.x4),
            horizontalArrangement = Arrangement.spacedBy(Tokens.x2),
        ) {
            item { Chip(tr("Para você"), genero == null) { genero = null } }
            items(generos) { g -> Chip(g, genero == g) { genero = g } }
        }
    }
}

@Composable
private fun CartaoDescobrir(c: Colecao, fi: Int, onda: OndaInfo?, decorrido: Float, pad: PaddingValues, nav: Navegacao, aoTocarInteira: () -> Unit) {
    val f = c.faixas[fi]
    val a = c.albuns[f.album.toInt()]
    val salvas = estado.playlists.firstOrNull { it.nome == SALVOS }?.faixas.orEmpty()
    val salva = f.caminho in salvas
    Box(Modifier.fillMaxSize()) {
        // a capa ao fundo, escurecida, e a mesma capa grande no meio
        Capa(f.capa ?: a.capa, Modifier.fillMaxSize(), raio = 0.dp, grande = true)
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Color.Black.copy(alpha = 0.55f), 0.5f to Color.Black.copy(alpha = 0.75f), 1f to cores.bg)))
        Column(
            Modifier.fillMaxSize().padding(pad).windowInsetsPadding(WindowInsets.statusBars).padding(top = 56.dp, start = Tokens.x5, end = Tokens.x5, bottom = Tokens.x4),
            verticalArrangement = Arrangement.Bottom,
        ) {
            // a capa fica com o espaço que sobra (em telas baixas ela encolhe, e a onda nunca some)
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                val lado = minOf(maxWidth * 0.86f, maxHeight - Tokens.x4)
                Capa(f.capa ?: a.capa, Modifier.size(lado), raio = Tokens.raioLarge, grande = true)
            }
            Spacer(Modifier.height(Tokens.x4))
            Row(verticalAlignment = Alignment.Bottom) {
                Column(Modifier.weight(1f)) {
                    Texto(f.titulo, Tokens.tipoTitle1, Color.White, linhas = 2)
                    Texto(f.artistas.joinToString(", "), Tokens.tipoBody, Color.White.copy(alpha = 0.85f))
                    val info = listOfNotNull(a.titulo, a.ano.takeIf { it > 0u }?.toString(), f.generos.firstOrNull()).joinToString(" · ")
                    Texto(info, Tokens.tipoCaption, Color.White.copy(alpha = 0.65f))
                }
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(Tokens.x3)) {
                    AcaoRedonda(if (f.amada) Icones.heartFill else Icones.heart, if (f.amada) tr("Amei") else tr("Amar"), f.amada) { estado.amar(listOf(f.caminho), !f.amada) }
                    AcaoRedonda(if (salva) Icones.bookmarkCheck else Icones.bookmark, if (salva) tr("Salva") else tr("Salvar"), salva) { salvar(f.caminho, salva) }
                    AcaoRedonda(Icones.disc3, tr("Álbum"), false) { nav.abrir(Tela.Album(c, f.album.toInt())) }
                    AcaoRedonda(Icones.play, tr("Inteira"), false) {
                        aoTocarInteira()
                        val faixas = a.faixas.map { it.toInt() }
                        estado.tocador.sairDaPrevia(devolver = false)
                        estado.tocador.tocar(c, faixas, faixas.indexOf(fi).coerceAtLeast(0))
                    }
                }
            }
            Spacer(Modifier.height(Tokens.x3))
            Onda(onda, decorrido)
        }
    }
}

/** A forma de onda com a janela da prévia realçada e quanto dela já tocou. */
@Composable
private fun Onda(o: OndaInfo?, decorrido: Float) {
    val cor = acento
    Canvas(Modifier.fillMaxWidth().height(32.dp)) {
        val picos = o?.picos ?: return@Canvas
        if (picos.isEmpty()) return@Canvas
        val n = picos.size
        val passo = size.width / n
        val bw = (passo * 0.55f).coerceIn(1.5f, 6f)
        val ini = (o.climaxS / o.duracaoS).toFloat()
        val fim = ((o.climaxS + PREVIA_MS / 1000.0) / o.duracaoS).toFloat().coerceAtMost(1f)
        val tocado = ini + (fim - ini) * decorrido
        drawRoundRect(cor.copy(alpha = 0.15f), Offset(size.width * ini, 0f), Size(size.width * (fim - ini), size.height), CornerRadius(6f, 6f))
        for (i in 0 until n) {
            val p = (picos[i].toInt() and 0xff) / 255f
            val h = (p * size.height * 0.9f).coerceAtLeast(bw)
            val x = i * passo + (passo - bw) / 2
            val frac = x / size.width
            val c = if (frac <= tocado) cor else Color.White.copy(alpha = if (frac in ini..fim) 0.55f else 0.3f)
            drawRoundRect(c, Offset(x, (size.height - h) / 2), Size(bw, h), CornerRadius(bw / 2, bw / 2))
        }
    }
}

@Composable
private fun AcaoRedonda(icone: ImageVector, rotulo: String, ativo: Boolean, acao: () -> Unit) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.size(52.dp).clip(CircleShape).background(if (ativo) acento else Color.White.copy(alpha = 0.16f)).toque(0.9f, rotulo, acao = acao),
            contentAlignment = Alignment.Center,
        ) { Icon(icone, rotulo, Modifier.size(24.dp), tint = Color.White) }
        Texto(rotulo, Tokens.tipoCaption, Color.White.copy(alpha = 0.85f))
    }
}

/** Põe (ou tira) a faixa da playlist "Salvos", criando-a na primeira vez. */
private fun salvar(caminho: String, salva: Boolean) {
    val existente = estado.playlists.firstOrNull { it.nome == SALVOS }
    estado.playlist { b ->
        when {
            existente == null -> { b.criarPlaylist(SALVOS, listOf(caminho)); trf("Salva em {p}", "p" to tr(SALVOS)) }
            salva -> { b.definirFaixasDaPlaylist(existente.id, existente.faixas - caminho); trf("Tirada de {p}", "p" to tr(SALVOS)) }
            else -> { b.adicionarAPlaylist(existente.id, listOf(caminho), true); trf("Salva em {p}", "p" to tr(SALVOS)) }
        }
    }
}
