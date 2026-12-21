//! O programa de um plugin com tudo o que ele abrir: quando ele acaba, por bem ou por mal, nada fica para trás.
//!
//! No Windows, um Job Object; no Linux e no macOS, um grupo de processos (quem cria uma sessão própria escapa dele).

use std::io;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

/// Quanto esperar os processos sumirem depois de encerrados: até lá, os arquivos deles seguem presos.
const SUMIR: Duration = Duration::from_secs(5);

pub(super) struct Processo {
    pub(super) filho: Child,
    grupo: sistema::Grupo,
    encerrado: bool,
}

impl Processo {
    pub(super) fn abrir(cmd: &mut Command) -> io::Result<Self> {
        let (filho, grupo) = sistema::abrir(cmd)?;
        Ok(Processo {
            filho,
            grupo,
            encerrado: false,
        })
    }

    pub(super) fn acabou(&mut self) -> io::Result<Option<ExitStatus>> {
        self.filho.try_wait()
    }

    /// Encerra o programa e todos os que vieram dele, e espera sumirem.
    pub(super) fn encerrar(&mut self) {
        if std::mem::replace(&mut self.encerrado, true) {
            return;
        }
        self.grupo.matar();
        let _ = self.filho.kill();
        let _ = self.filho.wait();
        let ate = Instant::now() + SUMIR;
        while self.grupo.vivo() && Instant::now() < ate {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Processo {
    fn drop(&mut self) {
        self.encerrar();
    }
}

#[cfg(windows)]
mod sistema {
    use std::io;
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation, QueryInformationJobObject,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };

    /// Fechar o Job encerra quem está nele: vale até se o app cair.
    pub(super) struct Grupo(OwnedHandle);

    pub(super) fn abrir(cmd: &mut Command) -> io::Result<(Child, Grupo)> {
        let grupo = Grupo::novo()?;
        // nasce parado: só anda depois de entrar no Job, e aí nada que ele abra fica de fora
        let mut filho = cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED).spawn()?;
        if let Err(e) = grupo.por(&filho).and_then(|()| soltar(filho.id())) {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err(e);
        }
        Ok((filho, grupo))
    }

    fn ou_erro(certo: bool) -> io::Result<()> {
        if certo { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    impl Grupo {
        fn novo() -> io::Result<Self> {
            // SAFETY: ponteiros nulos são aceitos (sem nome, segurança padrão); o handle só é adotado se for válido.
            let job = unsafe {
                let h = CreateJobObjectW(null(), null());
                ou_erro(!h.is_null())?;
                OwnedHandle::from_raw_handle(h)
            };
            // SAFETY: estrutura só de números e ponteiros, para a qual zero é válido.
            let mut l: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
            l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: o ponteiro e o tamanho são da mesma estrutura, viva durante a chamada.
            ou_erro(unsafe {
                SetInformationJobObject(
                    job.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const l).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) != 0
            })?;
            Ok(Grupo(job))
        }

        fn por(&self, filho: &Child) -> io::Result<()> {
            // SAFETY: os dois handles estão abertos.
            ou_erro(unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), filho.as_raw_handle()) != 0 })
        }

        pub(super) fn matar(&self) {
            // SAFETY: o handle está aberto.
            unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
        }

        pub(super) fn vivo(&self) -> bool {
            // SAFETY: zero é válido na estrutura; ponteiro e tamanho são dela.
            unsafe {
                let mut c: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = zeroed();
                QueryInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    (&raw mut c).cast(),
                    size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    null_mut(),
                ) != 0
                    && c.ActiveProcesses > 0
            }
        }
    }

    /// Põe para andar um processo criado parado (a `std` não entrega a thread principal dele).
    fn soltar(pid: u32) -> io::Result<()> {
        // SAFETY: cada handle é conferido antes de ser adotado, e `dwSize` diz o tamanho da estrutura preenchida.
        unsafe {
            let h = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            ou_erro(h != INVALID_HANDLE_VALUE)?;
            let foto = OwnedHandle::from_raw_handle(h);
            let mut t: THREADENTRY32 = zeroed();
            t.dwSize = size_of::<THREADENTRY32>() as u32;
            let mut ha = Thread32First(foto.as_raw_handle(), &raw mut t);
            while ha != 0 {
                if t.th32OwnerProcessID == pid {
                    let h = OpenThread(THREAD_SUSPEND_RESUME, 0, t.th32ThreadID);
                    ou_erro(!h.is_null())?;
                    let thread = OwnedHandle::from_raw_handle(h);
                    return ou_erro(ResumeThread(thread.as_raw_handle()) != u32::MAX);
                }
                ha = Thread32Next(foto.as_raw_handle(), &raw mut t);
            }
        }
        Err(io::ErrorKind::NotFound.into())
    }
}

#[cfg(unix)]
mod sistema {
    use std::io;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    pub(super) struct Grupo(i32);

    pub(super) fn abrir(cmd: &mut Command) -> io::Result<(Child, Grupo)> {
        let filho = cmd.process_group(0).spawn()?;
        let grupo = i32::try_from(filho.id()).map_err(io::Error::other)?;
        Ok((filho, Grupo(grupo)))
    }

    impl Grupo {
        pub(super) fn matar(&self) {
            // SAFETY: só manda um sinal; o número é o do grupo que criamos.
            unsafe { libc::kill(-self.0, libc::SIGKILL) };
        }

        pub(super) fn vivo(&self) -> bool {
            // SAFETY: o sinal 0 só pergunta se existe.
            unsafe { libc::kill(-self.0, 0) == 0 }
        }
    }
}
