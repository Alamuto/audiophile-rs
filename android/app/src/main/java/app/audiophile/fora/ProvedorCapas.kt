package app.audiophile.fora

import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import app.audiophile.estado
import app.audiophile.runCatching
import java.io.File
import java.io.FileNotFoundException
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull

/**
 * R7.14: capas para o Android Auto (e quem mais mostrar a sessão de mídia). O carro roda em outro
 * processo e não abre `file://` da pasta do app; aqui ele lê `content://app.audiophile.capas/<g|p>/<hash>`.
 * Só leitura, só capas: o hash é validado (hex) e o caminho vem do núcleo, nunca da URI.
 */
class ProvedorCapas : ContentProvider() {
    override fun onCreate(): Boolean {
        autoridade = "${context!!.packageName}.capas"
        return true
    }

    private fun arquivo(uri: Uri): File? {
        val partes = uri.pathSegments
        if (partes.size != 2) return null
        val grande = when (partes[0]) { "g" -> true; "p" -> false; else -> return null }
        val hash = partes[1]
        if (hash.isEmpty() || hash.length > 128 || !hash.all { it in '0'..'9' || it in 'a'..'f' }) return null
        runCatching { estado.caminhoCapa(hash, grande) }.getOrNull()?.let { c -> File(c).takeIf { it.isFile }?.let { return it } }
        // só no PC: traz agora (o carro espera pouco)
        runBlocking { withTimeoutOrNull(4_000) { runCatching { estado.streaming.capa(hash, grande) }.getOrNull() } }?.let { return File(it) }
        // partida a frio (o carro acorda o app): o núcleo ainda está abrindo; lê o cache direto
        val dir = File(context?.filesDir ?: return null, "capas")
        val nomes = if (grande) listOf("$hash-512.jpg") else listOf("$hash-256.jpg", "$hash-512.jpg")
        return nomes.map { File(dir, it) }.firstOrNull { it.isFile }
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw SecurityException("só leitura")
        val f = arquivo(uri) ?: throw FileNotFoundException(uri.toString())
        return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun getType(uri: Uri): String = "image/jpeg"

    override fun query(uri: Uri, p: Array<out String>?, s: String?, a: Array<out String>?, o: String?): Cursor? = null
    override fun insert(uri: Uri, v: ContentValues?): Uri? = null
    override fun delete(uri: Uri, s: String?, a: Array<out String>?) = 0
    override fun update(uri: Uri, v: ContentValues?, s: String?, a: Array<out String>?) = 0

    companion object {
        /** A do pacote instalado: a bancada instala outro ao lado do app. */
        private var autoridade = "app.audiophile.capas"

        /** A URI que a sessão de mídia publica para a capa `hash`. */
        fun uri(hash: String, grande: Boolean): Uri =
            Uri.parse("content://$autoridade/${if (grande) "g" else "p"}/$hash")
    }
}
