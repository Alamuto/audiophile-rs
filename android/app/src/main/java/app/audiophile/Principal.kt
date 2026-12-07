package app.audiophile

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import app.audiophile.tema.Tema
import app.audiophile.tema.Tokens
import app.audiophile.ui.App
import app.audiophile.ui.coresDaCapa

class Principal : ComponentActivity() {
    private val permissao =
        if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_AUDIO else Manifest.permission.READ_EXTERNAL_STORAGE

    private val pedir =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
            estado.permissao = ok
            if (ok) estado.varrer()
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        // o app é escuro: ícones claros nas barras do sistema
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        estado.pedirPermissao = { pedir.launch(permissao) }
        val tinha = estado.permissao
        estado.permissao = checkSelfPermission(permissao) == PackageManager.PERMISSION_GRANTED
        // a cada abertura fria, uma varredura incremental (só lê o que mudou)
        if (estado.permissao && !tinha) estado.varrer()
        setContent {
            // o acento do app inteiro nasce da capa que está tocando
            val c = estado.colecao
            val hash = estado.tocador.atual?.let { i -> c?.faixas?.getOrNull(i)?.let { c.albuns[it.album.toInt()].capa } }
            val cor = coresDaCapa(hash)
            Tema(if (hash != null) cor.acento else Tokens.acentoPadrao) { App() }
        }
    }
}
