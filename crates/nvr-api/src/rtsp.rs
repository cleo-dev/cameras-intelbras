use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

/// Caracteres permitidos sem escape no userinfo (RFC 3986 "unreserved").
const USERINFO: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Subtype {
    /// Stream principal (1080p), usado na câmera ampliada.
    Main,
    /// Stream extra (704x480), usado na grade.
    Extra,
}

impl Subtype {
    pub fn code(self) -> u8 {
        match self {
            Subtype::Main => 0,
            Subtype::Extra => 1,
        }
    }
}

/// URL de ao vivo. Contém credenciais: nunca registrar em log (use [`redact`]).
pub fn rtsp_url(
    host: &str,
    port: u16,
    user: &str,
    password: &str,
    channel: u32,
    subtype: Subtype,
) -> String {
    format!(
        "rtsp://{}:{}@{host}:{port}/cam/realmonitor?channel={channel}&subtype={}",
        utf8_percent_encode(user, USERINFO),
        utf8_percent_encode(password, USERINFO),
        subtype.code()
    )
}

const SCHEMES: [&str; 3] = ["rtsp://", "http://", "https://"];
const AUTHORITY_END: [char; 5] = ['/', ' ', '\'', '"', '\n'];

/// Troca `usuário:senha@` por `***@` em qualquer URL rtsp:// ou http(s):// do texto.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((pos, scheme)) = SCHEMES
        .iter()
        .filter_map(|p| rest.find(p).map(|i| (i, *p)))
        .min_by_key(|(i, _)| *i)
    {
        let start = pos + scheme.len();
        out.push_str(&rest[..start]);
        let authority = &rest[start..];
        let end = authority.find(AUTHORITY_END).unwrap_or(authority.len());
        match authority[..end].rfind('@') {
            Some(at) => {
                out.push_str("***@");
                rest = &authority[at + 1..];
            }
            None => rest = authority,
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_special_chars() {
        let u = rtsp_url("192.168.3.96", 554, "app", "p@ss:w/rd#%", 3, Subtype::Extra);
        assert_eq!(
            u,
            "rtsp://app:p%40ss%3Aw%2Frd%23%25@192.168.3.96:554/cam/realmonitor?channel=3&subtype=1"
        );
    }

    #[test]
    fn redacts_credentials() {
        let u = rtsp_url("10.0.0.1", 554, "app", "s3gr@do", 1, Subtype::Main);
        let r = redact(&format!("falha ao abrir '{u}': 401"));
        assert!(!r.contains("s3gr"));
        assert_eq!(
            r,
            "falha ao abrir 'rtsp://***@10.0.0.1:554/cam/realmonitor?channel=1&subtype=0': 401"
        );
    }

    #[test]
    fn redact_leaves_clean_urls() {
        assert_eq!(
            redact("GET http://10.0.0.1/cgi-bin/x ok"),
            "GET http://10.0.0.1/cgi-bin/x ok"
        );
        assert_eq!(redact("sem url"), "sem url");
    }
}
