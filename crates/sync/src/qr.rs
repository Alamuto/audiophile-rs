//! O QR do pareamento como matriz de módulos (a tela do PC e o terminal desenham).

use qrcode::{EcLevel, QrCode};

/// Matriz quadrada (`true` = escuro), sem a margem.
pub fn matriz(texto: &str) -> Option<Vec<Vec<bool>>> {
    let c = QrCode::with_error_correction_level(texto.as_bytes(), EcLevel::M).ok()?;
    let n = c.width();
    let cores = c.to_colors();
    Some(
        (0..n)
            .map(|y| (0..n).map(|x| cores[y * n + x] == qrcode::Color::Dark).collect())
            .collect(),
    )
}

/// O QR em texto, dois módulos por caractere na vertical (meios blocos), com margem de 2.
pub fn terminal(texto: &str) -> Option<String> {
    let m = matriz(texto)?;
    let n = m.len() as isize;
    let margem = 2isize;
    let escuro = |x: isize, y: isize| x >= 0 && y >= 0 && x < n && y < n && m[y as usize][x as usize];
    let mut s = String::new();
    let mut y = -margem;
    while y < n + margem {
        for x in -margem..n + margem {
            // fundo claro, módulo escuro: o terminal escuro inverte, então desenha o claro
            let (a, b) = (!escuro(x, y), !escuro(x, y + 1));
            s.push(match (a, b) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        s.push('\n');
        y += 2;
    }
    Some(s)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn qr_do_convite() {
        let link =
            "audiophile:parear?pc=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef&c=123456&n=PC";
        let m = matriz(link).unwrap();
        assert!(m.len() >= 21 && m.len() % 4 == 1, "lado de QR válido: {}", m.len());
        assert!(m.iter().all(|l| l.len() == m.len()));
        // os três marcadores de canto
        assert!(m[0][0] && m[0][m.len() - 1] && m[m.len() - 1][0]);
        let t = terminal(link).unwrap();
        assert_eq!(t.lines().count(), (m.len() + 4).div_ceil(2));
    }
}
