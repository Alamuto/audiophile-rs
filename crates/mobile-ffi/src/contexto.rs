//! O contexto do Android para quem o procura pelo `ndk_context` (o iroh: o DNS e as placas da rede ativa).
//!
//! Num app Kotlin ninguém o registra sozinho. Sem ele o iroh não lê o DNS da rede do celular e só usa servidores
//! públicos, que muita rede bloqueia.

use std::sync::Once;

use jni::JNIEnv;
use jni::objects::JObject;

static UMA_VEZ: Once = Once::new();

/// `app.audiophile.Contexto.registrar(Context)`: chamado uma vez, antes de qualquer rede.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_audiophile_Contexto_registrar(
    env: JNIEnv<'_>,
    _este: JObject<'_>,
    contexto: JObject<'_>,
) {
    let (Ok(vm), Ok(global)) = (env.get_java_vm(), env.new_global_ref(&contexto)) else {
        return;
    };
    UMA_VEZ.call_once(|| {
        // SAFETY: a JVM dura o processo inteiro, e a referência global é esquecida de propósito para nunca ser
        // solta; o contexto é o do aplicativo, não o de uma tela.
        unsafe {
            iroh::dns::install_android_jni_context(vm.get_java_vm_pointer().cast(), global.as_obj().as_raw().cast());
        }
        std::mem::forget(global);
    });
}
