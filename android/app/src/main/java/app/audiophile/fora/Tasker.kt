package app.audiophile.fora

import app.audiophile.trf
import app.audiophile.tr
import android.app.Activity
import android.content.Context
import android.os.Bundle
import androidx.activity.ComponentActivity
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
        val ok = Controle.executarEsperando(context) { it.prepare(); it.play() }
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
                        { consulta = it },
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(Tokens.raioMedium)).background(cores.surfaceOverlay).padding(Tokens.x3),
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
                    BotaoGrande(app.audiophile.tema.Icones.check, tr("Salvar"), true) { ajudante.finishForTasker() }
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
        val tipo = if (input.regular.tipo == "faixa") "faixa" else "album"
        val r = runBlocking { runCatching { estado.pc.chamar(JSONObject().put("op", "pedir").put("consulta", q).put("tipo", tipo)) } }
        return r.fold({ TaskerPluginResultSucess() }, { TaskerPluginResultError(3, it.message ?: tr("O PC não respondeu")) })
    }
}
