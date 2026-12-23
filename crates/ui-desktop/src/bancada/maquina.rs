//! A máquina simulada da bancada sem janela: núcleos e memória limitados, a pilha da linha principal
//! (para dizer onde travou) e a memória do processo.

use super::mundo::Cenario;

#[cfg(windows)]
pub(super) fn limitar_maquina(c: &Cenario) {
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessAffinityMask};
    unsafe {
        if c.nucleos > 0 {
            let mascara = if c.nucleos >= usize::BITS as usize {
                usize::MAX
            } else {
                // cada processo nos seus núcleos: todos no primeiro mediriam a fila, não o computador simulado
                let ha = std::thread::available_parallelism()
                    .map_or(1, |n| n.get())
                    .min(usize::BITS as usize);
                let folga = ha.saturating_sub(c.nucleos) + 1;
                ((1usize << c.nucleos) - 1) << (std::process::id() as usize / 4 % folga)
            };
            let _ = SetProcessAffinityMask(GetCurrentProcess(), mascara);
        }
        if c.memoria_mb > 0
            && let Ok(job) = CreateJobObjectW(None, None)
        {
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
            info.ProcessMemoryLimit = c.memoria_mb * 1024 * 1024;
            let _ = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            let _ = AssignProcessToJobObject(job, GetCurrentProcess());
        }
    }
}

#[cfg(not(windows))]
pub(super) fn limitar_maquina(_: &Cenario) {}

/// A pilha de outra linha de execução (a principal, travada), parada por um instante para ler.
#[cfg(all(windows, target_arch = "x86_64"))]
pub(super) fn pilha_de(tid: u32) -> String {
    use windows::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER,
    };
    use windows::Win32::System::Threading::{
        OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
    };
    let mut ips = Vec::new();
    unsafe {
        let Ok(h) = OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
            false,
            tid,
        ) else {
            return String::new();
        };
        SuspendThread(h);
        let mut ctx = Box::<CONTEXT>::default();
        ctx.ContextFlags = CONTEXT_FULL_AMD64;
        if GetThreadContext(h, &mut *ctx).is_ok() {
            for _ in 0..80 {
                let pc = ctx.Rip;
                if pc == 0 {
                    break;
                }
                ips.push(pc);
                let mut base = 0u64;
                let f = RtlLookupFunctionEntry(pc, &mut base, None);
                if f.is_null() {
                    ctx.Rip = *(ctx.Rsp as *const u64);
                    ctx.Rsp += 8;
                    continue;
                }
                let mut dados = std::ptr::null_mut();
                let mut quadro = 0u64;
                RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, pc, f, &mut *ctx, &mut dados, &mut quadro, None);
            }
        }
        ResumeThread(h);
    }
    let mut s = String::new();
    for ip in ips {
        let mut nome = None;
        backtrace::resolve(ip as *mut std::ffi::c_void, |sym| {
            if nome.is_none() {
                nome = Some(format!(
                    "{} ({}:{})",
                    sym.name().map(|n| n.to_string()).unwrap_or_default(),
                    sym.filename().map(|f| f.display().to_string()).unwrap_or_default(),
                    sym.lineno().unwrap_or(0)
                ));
            }
        });
        s.push_str(&nome.unwrap_or_else(|| format!("{ip:#x}")));
        s.push('\n');
    }
    s
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub(super) fn pilha_de(_: u32) -> String {
    String::new()
}

#[cfg(windows)]
pub(super) fn linha_atual() -> u32 {
    unsafe { windows::Win32::System::Threading::GetCurrentThreadId() }
}

#[cfg(not(windows))]
pub(super) fn linha_atual() -> u32 {
    0
}

/// Memória do processo em MB: (em uso, reservada).
#[cfg(windows)]
pub(super) fn memoria_mb() -> (f64, f64) {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut m as *mut _ as *mut _,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
    };
    if ok.is_err() {
        return (0.0, 0.0);
    }
    let mb = |b: usize| (b as f64 / 1_048_576.0 * 10.0).round() / 10.0;
    (mb(m.WorkingSetSize), mb(m.PrivateUsage))
}

#[cfg(not(windows))]
pub(super) fn memoria_mb() -> (f64, f64) {
    (0.0, 0.0)
}
