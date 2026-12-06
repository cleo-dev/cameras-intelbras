use crate::kv::{KvMap, index_after};

/// Canal do gravador. `number` começa em 1, como na URL RTSP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub number: u32,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamFormat {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EncodeInfo {
    pub number: u32,
    pub main: Option<StreamFormat>,
    pub extra: Option<StreamFormat>,
}

pub fn channels_from_titles(map: &KvMap) -> Vec<Channel> {
    let mut out: Vec<Channel> = map
        .iter()
        .filter_map(|(k, v)| {
            let (idx, tail) = index_after(k, "ChannelTitle")?;
            (tail == ".Name").then(|| Channel {
                number: idx as u32 + 1,
                name: v.clone(),
            })
        })
        .collect();
    out.sort_by_key(|c| c.number);
    out
}

fn stream_format(map: &KvMap, ch: usize, kind: &str) -> Option<StreamFormat> {
    let base = format!("Encode[{ch}].{kind}[0].Video.");
    let get = |f: &str| map.get(&format!("{base}{f}"));
    let codec = get("Compression")?.clone();
    let num = |f: &str| {
        get(f)
            .and_then(|v| v.parse::<f64>().ok())
            .map(|v| v as u32)
            .unwrap_or(0)
    };
    Some(StreamFormat {
        codec,
        width: num("Width"),
        height: num("Height"),
        fps: num("FPS"),
        bitrate_kbps: num("BitRate"),
    })
}

pub fn encode_infos(map: &KvMap) -> Vec<EncodeInfo> {
    let mut idxs: Vec<usize> = map
        .keys()
        .filter_map(|k| index_after(k, "Encode").map(|(i, _)| i))
        .collect();
    idxs.sort_unstable();
    idxs.dedup();
    idxs.into_iter()
        .map(|i| EncodeInfo {
            number: i as u32 + 1,
            main: stream_format(map, i, "MainFormat"),
            extra: stream_format(map, i, "ExtraFormat"),
        })
        .collect()
}

/// Resposta de `eventManager.cgi?action=getEventIndexes&code=VideoLoss`:
/// `channels[0]=2` (índices base 0). Devolve números de canal base 1.
pub fn video_loss_channels(map: &KvMap) -> Vec<u32> {
    let mut v: Vec<u32> = map
        .iter()
        .filter(|(k, _)| k.starts_with("channels["))
        .filter_map(|(_, v)| v.parse::<u32>().ok().map(|i| i + 1))
        .collect();
    v.sort_unstable();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kv::parse;

    #[test]
    fn channels_sorted_and_one_based() {
        let m = parse(
            "table.ChannelTitle[10].Name=CAM 11\ntable.ChannelTitle[0].Name=Portão\ntable.ChannelTitle[1].Name=CAM 2",
        );
        let c = channels_from_titles(&m);
        assert_eq!(
            c.iter().map(|c| c.number).collect::<Vec<_>>(),
            vec![1, 2, 11]
        );
        assert_eq!(c[0].name, "Portão");
    }

    #[test]
    fn encode_main_and_extra() {
        let m = parse(
            "table.Encode[0].MainFormat[0].Video.Compression=H.265\n\
             table.Encode[0].MainFormat[0].Video.Width=1920\n\
             table.Encode[0].MainFormat[0].Video.Height=1080\n\
             table.Encode[0].MainFormat[0].Video.FPS=15.000000\n\
             table.Encode[0].MainFormat[0].Video.BitRate=1024\n\
             table.Encode[0].ExtraFormat[0].Video.Compression=H.264\n\
             table.Encode[0].ExtraFormat[0].Video.Width=704\n\
             table.Encode[0].ExtraFormat[0].Video.Height=480\n\
             table.Encode[1].MainFormat[0].Video.Compression=H.264",
        );
        let e = encode_infos(&m);
        assert_eq!(e.len(), 2);
        let main = e[0].main.as_ref().unwrap();
        assert_eq!(
            (
                main.codec.as_str(),
                main.width,
                main.height,
                main.fps,
                main.bitrate_kbps
            ),
            ("H.265", 1920, 1080, 15, 1024)
        );
        assert_eq!(e[0].extra.as_ref().unwrap().width, 704);
        assert_eq!(e[1].number, 2);
        assert!(e[1].extra.is_none());
    }

    #[test]
    fn video_loss() {
        let m = parse("channels[0]=8\nchannels[1]=2");
        assert_eq!(video_loss_channels(&m), vec![3, 9]);
    }
}
