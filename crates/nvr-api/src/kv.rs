//! Parser das respostas texto da API CGI, no formato `table.X[0].Y=valor`.

use std::collections::BTreeMap;

/// Mapa chave → valor, com o prefixo `table.` removido.
pub type KvMap = BTreeMap<String, String>;

pub fn parse(body: &str) -> KvMap {
    body.lines()
        .filter_map(|line| {
            let (k, v) = line.trim().split_once('=')?;
            let k = k.trim();
            if k.is_empty() {
                return None;
            }
            let k = k.strip_prefix("table.").unwrap_or(k);
            Some((k.to_string(), v.trim().to_string()))
        })
        .collect()
}

/// Lê o índice entre colchetes logo após `prefix`, ex.: `ChannelTitle[3].Name` → (3, ".Name").
pub(crate) fn index_after<'a>(key: &'a str, prefix: &str) -> Option<(usize, &'a str)> {
    let rest = key.strip_prefix(prefix)?.strip_prefix('[')?;
    let (idx, tail) = rest.split_once(']')?;
    Some((idx.parse().ok()?, tail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines_and_strips_table() {
        let m = parse(
            "table.ChannelTitle[0].Name=CAM 1\r\ntable.ChannelTitle[1].Name=Portão\r\n\r\nlixo\r\n",
        );
        assert_eq!(m.len(), 2);
        assert_eq!(m["ChannelTitle[0].Name"], "CAM 1");
        assert_eq!(m["ChannelTitle[1].Name"], "Portão");
    }

    #[test]
    fn keeps_equals_in_value() {
        let m = parse("version=4.000.00IB002.17, build : 2021-10-18\nx=a=b");
        assert_eq!(m["version"], "4.000.00IB002.17, build : 2021-10-18");
        assert_eq!(m["x"], "a=b");
    }

    #[test]
    fn index_after_works() {
        assert_eq!(
            index_after("ChannelTitle[12].Name", "ChannelTitle"),
            Some((12, ".Name"))
        );
        assert_eq!(index_after("Other[1].Name", "ChannelTitle"), None);
    }
}
