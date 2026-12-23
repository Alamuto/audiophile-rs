package app.audiophile

import app.audiophile.ui.Ui
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.audiophile_nucleo.lerConvite

/** Por onde o convite do PC chegou. */
enum class OrigemDoConvite {
    /** Um link `audiophile:` aberto por fora: uma página, uma mensagem, outro app. Ninguém garante de quem é. */
    Link,

    /** A câmera daqui, apontada pela pessoa para a tela do PC. */
    Qr,
    Colado,
}

/** O que a pessoa precisa responder antes de parear. */
enum class PerguntaDeParear { Nenhuma, Parear, TrocarDePc }

/**
 * Parear passa a música, as estatísticas e os pedidos deste celular para aquele PC, e quem aprova é o próprio PC do
 * convite: a única trava contra um convite de outra pessoa é a resposta daqui.
 */
fun perguntaDeParear(origem: OrigemDoConvite, pcDoConvite: String, pcAtual: String?): PerguntaDeParear =
    when {
        pcAtual != null && pcAtual != pcDoConvite -> PerguntaDeParear.TrocarDePc
        pcAtual == null && origem == OrigemDoConvite.Qr -> PerguntaDeParear.Nenhuma
        else -> PerguntaDeParear.Parear
    }

/**
 * O único caminho até [Pc.parear]: pergunta o que for preciso e só então pareia. Cancelar não muda nada do pareamento
 * de agora. `aoComecar` roda quando a pessoa já disse sim.
 */
fun Pc.pedirParaParear(link: String, origem: OrigemDoConvite, aoComecar: () -> Unit = {}, aoTerminar: (String?) -> Unit) {
    val c = lerConvite(link) ?: return aoTerminar(tr("Este link de pareamento não vale. Copie de novo o do PC."))
    val nome = c.nome.trim().take(60).ifEmpty { tr("PC sem nome") }
    val parear = {
        aoComecar()
        parear(link, aoTerminar)
    }
    val atual = info
    val pergunta = perguntaDeParear(origem, c.chave, atual?.chave)
    if (pergunta == PerguntaDeParear.Nenhuma) return parear()
    val texto = trf("O PC vai mandar música para este celular e receber os pedidos e as estatísticas daqui. Só confirme se o código {codigo} é o que aparece no seu PC.", "codigo" to c.codigo.take(12))
    Ui.confirmar =
        Triple(trf("Parear com “{nome}”?", "nome" to nome), texto) {
            if (pergunta == PerguntaDeParear.Parear) parear()
            else
                estado.escopo.launch {
                    // o segundo "sim" fica no lugar do primeiro: um toque duplo não pode valer pelos dois
                    delay(500)
                    Ui.confirmar =
                        Triple(
                            trf("Trocar de PC e deixar “{nome}”?", "nome" to atual?.nome.orEmpty()),
                            trf("Este celular já está pareado. Ele passa a falar só com “{novo}”; para voltar, é preciso parear de novo. A música que já chegou fica.", "novo" to nome),
                            parear,
                        )
                }
        }
}
