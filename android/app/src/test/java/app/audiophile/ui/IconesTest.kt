package app.audiophile.ui

import androidx.compose.ui.graphics.vector.ImageVector
import app.audiophile.tema.Icones
import org.junit.Assert.assertEquals
import org.junit.Test

class IconesTest {
    /** Em árabe a tela é ao contrário: um ícone que diz "para trás" ou "para a frente" tem de virar junto. */
    @Test
    fun `o que aponta para um lado vira nas linguas da direita para a esquerda`() {
        val todos = Icones::class.java.methods.filter { it.returnType == ImageVector::class.java }.map { it.invoke(Icones) as ImageVector }
        val viram = todos.filter { it.autoMirror }.map { it.name }.sorted()
        assertEquals(listOf("arrow-left", "chevron-left", "chevron-right", "send"), viram)
        val esquecidos = todos.filter { !it.autoMirror && Regex("(^|-)(left|right)($|-)").containsMatchIn(it.name) }.map { it.name }
        assertEquals(emptyList<String>(), esquecidos)
    }
}
