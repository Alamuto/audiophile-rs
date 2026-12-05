//! Mola física interrompível (design system v2, seção 5). Mudar o alvo no meio do caminho preserva a
//! velocidade: nada dá tranco.

#[derive(Clone, Copy, Debug)]
pub struct Mola {
    pub pos: f32,
    pub vel: f32,
    pub alvo: f32,
    rigidez: f32,
    amortecimento: f32,
}

impl Mola {
    /// `resposta` em segundos e `fracao` de amortecimento (1 = crítico, < 1 ultrapassa), como nos tokens.
    pub fn nova(valor: f32, resposta: f32, fracao: f32) -> Self {
        let w = std::f32::consts::TAU / resposta;
        Self {
            pos: valor,
            vel: 0.0,
            alvo: valor,
            rigidez: w * w,
            amortecimento: 2.0 * fracao * w,
        }
    }

    /// Mola com o nome dos tokens (`snappy`, `smooth`, `bouncy`, `flight`, `gentle`, `drag`).
    pub fn de(nome: &str, v: f32) -> Self {
        let (r, f) = crate::tokens::t().mola(nome);
        Self::nova(v, r, f)
    }

    pub fn ir(&mut self, alvo: f32) {
        self.alvo = alvo;
    }

    /// Avança `dt` segundos em passos de no máximo 1 ms (estável mesmo se um quadro atrasar).
    pub fn avancar(&mut self, dt: f32) {
        let mut resto = dt.min(0.1);
        while resto > 0.0 {
            let h = resto.min(0.001);
            let forca = -self.rigidez * (self.pos - self.alvo) - self.amortecimento * self.vel;
            self.vel += forca * h;
            self.pos += self.vel * h;
            resto -= h;
        }
        if self.repousou() {
            self.pos = self.alvo;
            self.vel = 0.0;
        }
    }

    /// Repouso: menos de 0,1% do curso e velocidade desprezível (equivale a < 0,5 px numa tela).
    pub fn repousou(&self) -> bool {
        (self.pos - self.alvo).abs() < 0.001 && self.vel.abs() < 0.01
    }

    /// Movimento reduzido: vai direto ao destino.
    pub fn saltar(&mut self) {
        self.pos = self.alvo;
        self.vel = 0.0;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn simular(mut m: Mola, segundos: f32) -> (f32, f32) {
        let mut maximo = m.pos;
        let passos = (segundos * 120.0) as usize;
        for _ in 0..passos {
            m.avancar(1.0 / 120.0);
            maximo = maximo.max(m.pos);
        }
        (m.pos, maximo)
    }

    #[test]
    fn amortecimento_critico_nao_ultrapassa() {
        let mut m = Mola::de("smooth", 0.0);
        m.alvo = 1.0;
        let (fim, maximo) = simular(m, 2.0);
        assert!((fim - 1.0).abs() < 1e-6);
        assert!(maximo <= 1.0 + 1e-4, "ultrapassou: {maximo}");
    }

    #[test]
    fn flight_ultrapassa_pouco_e_assenta() {
        let mut m = Mola::de("flight", 0.0);
        m.alvo = 1.0;
        let (fim, maximo) = simular(m, 2.0);
        assert!((fim - 1.0).abs() < 1e-6);
        assert!(maximo > 1.0 && maximo < 1.03, "ultrapassagem {maximo}");
    }

    #[test]
    fn interromper_preserva_velocidade() {
        let mut m = Mola::de("flight", 0.0);
        m.alvo = 1.0;
        for _ in 0..12 {
            m.avancar(1.0 / 120.0);
        }
        let v = m.vel;
        m.alvo = 0.0; // o usuário voltou no meio
        assert_eq!(m.vel, v, "a velocidade não pode zerar ao trocar o alvo");
        let (fim, _) = simular(m, 3.0);
        assert!(fim.abs() < 1e-6);
    }

    #[test]
    fn assenta_no_tempo_da_resposta() {
        // Resposta 0,40 s com amortecimento crítico: a 1% do destino em menos de 0,5 s.
        let mut m = Mola::de("smooth", 0.0);
        m.alvo = 1.0;
        let mut t = 0.0;
        while (m.pos - 1.0).abs() > 0.01 {
            m.avancar(1.0 / 120.0);
            t += 1.0 / 120.0;
        }
        assert!(t < 0.5, "demorou {t} s");
    }
}
