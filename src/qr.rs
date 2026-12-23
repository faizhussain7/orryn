use std::fmt::Write;

use qrcodegen::{QrCode, QrCodeEcc};

const QUIET: i32 = 2;
const EYE: i32 = 7;

pub struct Code {
    pub side: f32,
    pub body: String,
}

pub fn draw(text: &str) -> Option<Code> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let size = code.size();
    let eyes = [(0, 0), (size - EYE, 0), (0, size - EYE)];
    let in_eye = |x: i32, y: i32| eyes.iter().any(|&(ex, ey)| (ex..ex + EYE).contains(&x) && (ey..ey + EYE).contains(&y));
    let mut dots = String::new();
    for y in 0..size {
        let mut x = 0;
        while x < size {
            if !code.get_module(x, y) || in_eye(x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while x < size && code.get_module(x, y) && !in_eye(x, y) {
                x += 1;
            }
            let _ = write!(
                dots,
                "M{:.2} {:.2}h{:.2}a.42 .42 0 0 1 0 .84h-{:.2}a.42 .42 0 0 1 0 -.84z",
                (start + QUIET) as f32 + 0.5,
                (y + QUIET) as f32 + 0.08,
                (x - start) as f32 - 1.0,
                (x - start) as f32 - 1.0,
            );
        }
    }
    let mut body = format!(r#"<path fill="currentColor" d="{dots}"/>"#);
    for (x, y) in eyes {
        let (x, y) = (x + QUIET, y + QUIET);
        let _ = write!(
            body,
            r#"<rect x="{}.5" y="{}.5" width="6" height="6" rx="1.8" fill="none" stroke="currentColor" stroke-width="1"/><rect x="{}" y="{}" width="3" height="3" rx="0.9" fill="currentColor"/>"#,
            x,
            y,
            x + 2,
            y + 2,
        );
    }
    Some(Code { side: (size + 2 * QUIET) as f32, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_payment_code_can_be_drawn() {
        for amount in crate::support::AMOUNTS {
            let code = draw(&crate::support::upi_link(amount)).unwrap();
            assert!(code.side > 30.0 && code.side < 60.0, "{}", code.side);
            assert_eq!(code.body.matches("<rect").count(), 6);
        }
        assert!(draw(crate::support::PAYPAL_LINK).is_some());
    }
}
