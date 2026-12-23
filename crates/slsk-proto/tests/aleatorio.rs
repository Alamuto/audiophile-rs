//! Entrada hostil: o que vem da rede do Soulseek é de qualquer um. Bytes aleatórios e tamanhos
//! absurdos em todas as mensagens que o cliente lê não podem derrubar o app (pânico, ou alocar
//! gigabytes porque um campo diz que vem uma lista de 4 bilhões de itens).

use slsk_proto::pares::Par;
use slsk_proto::pares::abertura::Abertura;
use slsk_proto::pares::distribuida::Distribuida;
use slsk_proto::servidor::recebe::Recebe;

/// xorshift64*: determinístico, para a falha poder ser repetida.
struct Sorte(u64);

impl Sorte {
    fn prox(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.prox() as u8).collect()
    }
}

/// Corpos que um atacante mandaria: vazio, aleatório, só 0xff (contagens e tamanhos no máximo),
/// e um tamanho de lista enorme seguido de pouco dado.
fn corpos(s: &mut Sorte) -> Vec<Vec<u8>> {
    let mut v = vec![Vec::new(), vec![0xff; 4], vec![0xff; 64], vec![0; 64]];
    for _ in 0..40 {
        let n = (s.prox() % 300) as usize;
        v.push(s.bytes(n));
    }
    let mut enorme = 0xffff_fff0u32.to_le_bytes().to_vec();
    enorme.extend(s.bytes(32));
    v.push(enorme);
    v
}

#[test]
fn mensagens_do_servidor_e_dos_pares_nao_derrubam() {
    let mut s = Sorte(0x9e37_79b9_7f4a_7c15);
    for codigo in 0u32..1600 {
        for c in corpos(&mut s) {
            let _ = Recebe::decodificar(codigo, &c);
            let _ = Par::decodificar(codigo, &c);
        }
    }
    for codigo in 0u8..=255 {
        for c in corpos(&mut s) {
            let _ = Abertura::decodificar(codigo, &c);
            let _ = Distribuida::decodificar(codigo, &c);
        }
    }
}

#[test]
fn quadros_e_compressao_hostis_nao_derrubam() {
    let mut s = Sorte(42);
    for _ in 0..5_000 {
        let n = (s.prox() % 200) as usize;
        let b = s.bytes(n);
        let _ = slsk_proto::split_frame(&b);
        let _ = slsk_proto::split_frame_curto(&b);
        let _ = slsk_proto::campo::descomprimir(&b);
    }
    // um quadro que diz ter 4 GB não pode virar uma alocação de 4 GB
    let mut q = u32::MAX.to_le_bytes().to_vec();
    q.extend([1, 0, 0, 0]);
    assert!(slsk_proto::split_frame(&q).is_err());
}

/// Nem a senha nem o MD5 dela saem num `{:?}`, sozinhos ou dentro do enum do canal.
#[test]
fn senha_fora_do_debug() {
    use slsk_proto::servidor::envio::{ChangePassword, Envio, Login};
    let l = Login::novo("fulana", "segredo-123");
    let md5 = l.checksum.clone();
    let troca = ChangePassword {
        senha: "segredo-123".into(),
    };
    for t in [
        format!("{l:?}"),
        format!("{:#?}", Envio::from(l.clone())),
        format!("{troca:?}"),
        format!("{:?}", Envio::from(troca.clone())),
    ] {
        assert!(!t.contains("segredo-123") && !t.contains(&md5), "{t}");
        assert!(t.contains("senha") && t.contains("***"), "{t}");
    }
    assert!(format!("{l:?}").contains("fulana"));
}
