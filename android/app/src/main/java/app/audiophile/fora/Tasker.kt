package app.audiophile.fora

import app.audiophile.Dado
import app.audiophile.fixo
import app.audiophile.runCatching
import app.audiophile.vale
import app.audiophile.Registro
import app.audiophile.trf
import app.audiophile.tr
import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.core.app.NotificationCompat
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import app.audiophile.Principal
import app.audiophile.estado
import app.audiophile.tema.Tema
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.cores
import app.audiophile.tema.estilo
import app.audiophile.ui.BotaoGrande
import app.audiophile.ui.Chip
import com.joaomgcd.taskerpluginlibrary.action.TaskerPluginRunnerActionNoOutput
import com.joaomgcd.taskerpluginlibrary.action.TaskerPluginRunnerActionNoOutputOrInput
import com.joaomgcd.taskerpluginlibrary.config.TaskerPluginConfig
import com.joaomgcd.taskerpluginlibrary.config.TaskerPluginConfigHelperNoOutput
import com.joaomgcd.taskerpluginlibrary.config.TaskerPluginConfigHelperNoOutputOrInput
import com.joaomgcd.taskerpluginlibrary.config.TaskerPluginConfigNoInput
import com.joaomgcd.taskerpluginlibrary.input.TaskerInput
import com.joaomgcd.taskerpluginlibrary.input.TaskerInputField
import com.joaomgcd.taskerpluginlibrary.input.TaskerInputRoot
import com.joaomgcd.taskerpluginlibrary.runner.TaskerPluginResult
import com.joaomgcd.taskerpluginlibrary.runner.TaskerPluginResultError
import com.joaomgcd.taskerpluginlibrary.runner.TaskerPluginResultSucess
import kotlinx.coroutines.runBlocking
import org.json.JSONObject

// ── Tasker: "Tocar" (a fila de antes, ou continuar) ──

class TocarHelper(config: TaskerPluginConfig<Unit>) : TaskerPluginConfigHelperNoOutputOrInput<TocarRunner>(config) {
    override val runnerClass: Class<TocarRunner> get() = TocarRunner::class.java

    override fun addToStringBlurb(input: TaskerInput<Unit>, blurbBuilder: StringBuilder) {
        blurbBuilder.append(tr("Toca a fila do Audiophile"))
    }
}

class ConfigTocar : Activity(), TaskerPluginConfigNoInput {
    override val context: Context get() = applicationContext
    private val ajudante by lazy { TocarHelper(this) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        ajudante.finishForTasker()
    }
}

class TocarRunner : TaskerPluginRunnerActionNoOutputOrInput() {
    override fun run(context: Context, input: TaskerInput<Unit>): TaskerPluginResult<Unit> {
        val ok = Registro.acao("tasker.tocar") { Controle.executarEsperando(context) { it.prepare(); it.play() }.also { if (!it) Registro.marcar(fixo("sem_resposta")) } }
        return if (ok) TaskerPluginResultSucess() else TaskerPluginResultError(1, tr("O player não respondeu"))
    }
}

// ── Tasker: "Pedir ao PC" ──

@TaskerInputRoot
class PedirInput
@JvmOverloads
constructor(
    @field:TaskerInputField("consulta", labelResIdName = "tasker_consulta") var consulta: String? = null,
    @field:TaskerInputField("tipo", labelResIdName = "tasker_tipo") var tipo: String? = null,
)

class PedirHelper(config: TaskerPluginConfig<PedirInput>) : TaskerPluginConfigHelperNoOutput<PedirInput, PedirRunner>(config) {
    override val runnerClass: Class<PedirRunner> get() = PedirRunner::class.java
    override val inputClass: Class<PedirInput> get() = PedirInput::class.java

    override fun addToStringBlurb(input: TaskerInput<PedirInput>, blurbBuilder: StringBuilder) {
        blurbBuilder.clear()
        blurbBuilder.append(trf("Pede ao PC: {c} ({t})", "c" to input.regular.consulta.orEmpty(), "t" to if (input.regular.tipo == "faixa") tr("faixa") else tr("álbum")))
    }
}

class ConfigPedir : ComponentActivity(), TaskerPluginConfig<PedirInput> {
    override val context: Context get() = applicationContext
    private val ajudante by lazy { PedirHelper(this) }
    private var consulta by mutableStateOf("")
    private var tipo by mutableStateOf("album")

    override val inputForTasker: TaskerInput<PedirInput> get() = TaskerInput(PedirInput(consulta, tipo))

    override fun assignFromInput(input: TaskerInput<PedirInput>) {
        consulta = input.regular.consulta.orEmpty()
        tipo = input.regular.tipo ?: "album"
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        ajudante.onCreate()
        setContent {
            Tema(Tokens.acentoPadrao) {
                Column(Modifier.fillMaxSize().background(cores.bg).padding(Tokens.x6)) {
                    Spacer(Modifier.height(Tokens.x8))
                    Texto(tr("Pedir ao PC"), Tokens.tipoTitle1)
                    Spacer(Modifier.height(Tokens.x2))
                    Texto(tr("Aceita variáveis do Tasker, como %avcomm."), Tokens.tipoCaption, cores.textMuted)
                    Spacer(Modifier.height(Tokens.x4))
                    BasicTextField(
                        consulta,
                        { consulta = it; Registro.digitou("tasker", it) },
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(Tokens.raioMedium)).background(cores.surfaceOverlay).padding(Tokens.x3).semantics { contentDescription = tr("Pedir ao PC") },
                        textStyle = estilo(Tokens.tipoBody, cores.text),
                        cursorBrush = SolidColor(cores.text),
                        singleLine = true,
                    )
                    Spacer(Modifier.height(Tokens.x3))
                    Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                        Chip(tr("Álbum"), tipo == "album") { tipo = "album" }
                        Chip(tr("Faixa"), tipo == "faixa") { tipo = "faixa" }
                    }
                    Spacer(Modifier.height(Tokens.x6))
                    BotaoGrande(app.audiophile.tema.Icones.check, tr("Salvar"), true) {
                        // montar a tarefa é o sim da pessoa
                        estado.prefs.pedidosDoTasker = true
                        ajudante.finishForTasker()
                    }
                }
            }
        }
    }
}

class PedirRunner : TaskerPluginRunnerActionNoOutput<PedirInput>() {
    override fun run(context: Context, input: TaskerInput<PedirInput>): TaskerPluginResult<Unit> {
        val q = input.regular.consulta?.trim().orEmpty()
        if (q.isEmpty()) return TaskerPluginResultError(1, tr("Consulta vazia"))
        if (!estado.pc.pareado) return TaskerPluginResultError(2, tr("Nenhum PC pareado"))
        if (!estado.prefs.pedidosDoTasker) {
            avisarBloqueio(context)
            return TaskerPluginResultError(4, tr("O Audiophile não deixou: permita os pedidos do Tasker nas configurações dele"))
        }
        val tipo = if (input.regular.tipo == "faixa") "faixa" else "album"
        val r = Registro.acao("tasker.pedir", "tipo" vale Dado("f", tipo), "tamanho" vale q.length) { runBlocking { runCatching { estado.pc.chamar(JSONObject().put("op", "pedir").put("consulta", q).put("tipo", tipo)) } }.onFailure { Registro.falhou(it) } }
        return r.fold({ TaskerPluginResultSucess() }, { TaskerPluginResultError(3, it.message ?: tr("O PC não respondeu")) })
    }
}

const val PERMITIR_TASKER = "app.audiophile.PERMITIR_TASKER"
private const val CANAL = "pedidos-de-fora"
private const val NOTA = 7302

/** Quem já usava o Tasker precisa saber por que parou, e como voltar: um toque abre a pergunta no app. */
private fun avisarBloqueio(ctx: Context) {
    val nm = ctx.getSystemService(NotificationManager::class.java)
    nm.createNotificationChannel(NotificationChannel(CANAL, tr("Pedidos de outros apps"), NotificationManager.IMPORTANCE_DEFAULT))
    val abrir = Intent(ctx, Principal::class.java).setAction(PERMITIR_TASKER).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    val texto = tr("Toque para permitir, se foi você que montou essa tarefa no Tasker.")
    nm.notify(
        NOTA,
        NotificationCompat.Builder(ctx, CANAL)
            .setSmallIcon(app.audiophile.R.drawable.media3_notification_small_icon)
            .setContentTitle(tr("Um app tentou pedir música ao PC"))
            .setContentText(texto)
            .setStyle(NotificationCompat.BigTextStyle().bigText(texto))
            .setOnlyAlertOnce(true)
            .setAutoCancel(true)
            .setContentIntent(PendingIntent.getActivity(ctx, 0, abrir, PendingIntent.FLAG_IMMUTABLE))
            .build(),
    )
}
