package app.audiophile.ui

import app.audiophile.runCatching
import app.audiophile.tr
import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import app.audiophile.OrigemDoConvite
import app.audiophile.estado
import app.audiophile.pedirParaParear
import app.audiophile.tema.Icones
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.tato
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors

/** Lê o QR do PC com a câmera (CameraX + ZXing, tudo no aparelho) e pareia. */
@Composable
fun TelaLerQr(nav: Navegacao) {
    val ctx = LocalContext.current
    val view = LocalView.current
    var permitida by remember { mutableStateOf(ctx.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) }
    var situacao by remember { mutableStateOf(tr("Aponte para o QR na tela Aparelhos do PC")) }
    var lido by remember { mutableStateOf(false) }
    val pedir = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { permitida = it }
    LaunchedEffect(Unit) { if (!permitida) pedir.launch(Manifest.permission.CAMERA) }

    Box(Modifier.fillMaxSize().background(Color.Black)) {
        if (permitida) {
            Camera { texto ->
                if (lido || !texto.startsWith("audiophile:")) return@Camera
                lido = true
                view.post { view.tato(Tato.Confirmar) }
                situacao = tr("Pareando…")
                // com um PC já pareado há perguntas: elas aparecem sobre a tela de antes, sem a câmera relendo o QR
                val direto = !estado.pc.pareado
                if (!direto) nav.voltar()
                estado.pc.pedirParaParear(texto, OrigemDoConvite.Qr) { erro ->
                    if (!direto) return@pedirParaParear Ui.avisar(erro ?: tr("Pareado. Agora permita este celular no PC."))
                    if (erro == null) {
                        Ui.avisar(tr("Pareado. Agora permita este celular no PC."))
                        nav.voltar()
                    } else {
                        situacao = erro
                        lido = false
                    }
                }
            }
            // a mira
            Box(Modifier.align(Alignment.Center).size(240.dp).border(3.dp, acento, RoundedCornerShape(Tokens.raioLarge)))
        } else {
            Column(Modifier.align(Alignment.Center).padding(Tokens.x6), horizontalAlignment = Alignment.CenterHorizontally) {
                Texto(tr("Sem a câmera não dá para ler o QR"), Tokens.tipoHeadline, Color.White, centro = true, linhas = 2)
                Texto(tr("Use “Colar o link” na aba PC, ou permita a câmera nas configurações do Android."), Tokens.tipoCallout, Color.White.copy(alpha = 0.7f), centro = true, linhas = 3)
            }
        }
        Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(comLetra(56.dp)).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
            BotaoIcone(Icones.x, tr("Fechar"), Color.White) { nav.voltar() }
        }
        Texto(situacao, Tokens.tipoCallout, Color.White, centro = true, linhas = 3, modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 96.dp, start = Tokens.x6, end = Tokens.x6))
    }
}

@Composable
private fun Camera(aoLer: (String) -> Unit) {
    val ctx = LocalContext.current
    val dono = LocalLifecycleOwner.current
    val executor = remember { Executors.newSingleThreadExecutor() }
    val leitor = remember { MultiFormatReader().apply { setHints(mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE))) } }
    DisposableEffect(Unit) { onDispose { executor.shutdown() } }
    AndroidView(
        factory = { c ->
            val pv = PreviewView(c)
            val futuro = ProcessCameraProvider.getInstance(c)
            futuro.addListener(
                {
                    val prov = futuro.get()
                    val preview = Preview.Builder().build().also { it.setSurfaceProvider(pv.surfaceProvider) }
                    val analise = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
                    analise.setAnalyzer(executor) { img -> decodificar(leitor, img)?.let { t -> pv.post { aoLer(t) } } }
                    runCatching {
                        prov.unbindAll()
                        prov.bindToLifecycle(dono, CameraSelector.DEFAULT_BACK_CAMERA, preview, analise)
                    }
                },
                ContextCompat.getMainExecutor(ctx),
            )
            pv
        },
        modifier = Modifier.fillMaxSize(),
    )
}

/** O plano Y da imagem já é a luminância que o ZXing quer. */
private fun decodificar(leitor: MultiFormatReader, img: ImageProxy): String? =
    img.use {
        val plano = it.planes[0]
        val buf = plano.buffer
        val dados = ByteArray(buf.remaining()).also { b -> buf.get(b) }
        val fonte = PlanarYUVLuminanceSource(dados, plano.rowStride, it.height, 0, 0, it.width, it.height, false)
        runCatching { leitor.decodeWithState(BinaryBitmap(HybridBinarizer(fonte))).text }.getOrNull().also { leitor.reset() }
    }
