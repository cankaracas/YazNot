//! Minimal ZIP (NPZ) and NumPy `.npy` binary parsers.

use std::io::Read;

use flate2::read::DeflateDecoder;

#[derive(Debug, Clone, PartialEq)]
pub enum NpyData {
    F32(Vec<f32>),
    F64(Vec<f64>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct NpyArray {
    pub data: NpyData,
    pub shape: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct ModelTables {
    pub window: Vec<f64>,
    pub mel: Vec<f64>,
    pub mel_rows: usize,
    pub mel_cols: usize,
    pub gates: Vec<f32>,
    pub pass_embed: Vec<f32>,
    pub pass_count: usize,
    pub pass_dim: usize,
}

const MAX_DECOMPRESSED_ENTRY_BYTES: usize = 64 * 1024 * 1024;

fn read_u16(buf: &[u8], o: usize) -> Result<u16, String> {
    let end = o
        .checked_add(2)
        .ok_or_else(|| "Error: npz/npy: unexpected end of buffer".to_string())?;
    if end > buf.len() {
        return Err("Error: npz/npy: unexpected end of buffer".to_string());
    }
    Ok(u16::from_le_bytes([buf[o], buf[o + 1]]))
}

fn read_u32(buf: &[u8], o: usize) -> Result<u32, String> {
    let end = o
        .checked_add(4)
        .ok_or_else(|| "Error: npz/npy: unexpected end of buffer".to_string())?;
    if end > buf.len() {
        return Err("Error: npz/npy: unexpected end of buffer".to_string());
    }
    Ok(u32::from_le_bytes([
        buf[o],
        buf[o + 1],
        buf[o + 2],
        buf[o + 3],
    ]))
}

/// Unpack a ZIP archive into `(name, bytes)` pairs (supports method 0 stored and method 8 deflate-raw).
pub fn unzip_entries(buf: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if buf.len() < 22 {
        return Err("Error: npz: ZIP son kaydı bulunamadı".to_string());
    }
    let start = buf.len().saturating_sub(66_000);
    let mut eocd: Option<usize> = None;
    for i in (start..=buf.len() - 22).rev() {
        if buf[i] == 0x50 && buf[i + 1] == 0x4b && buf[i + 2] == 0x05 && buf[i + 3] == 0x06 {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.ok_or_else(|| "Error: npz: ZIP son kaydı bulunamadı".to_string())?;
    let count = read_u16(buf, eocd + 10)? as usize;
    let mut p = read_u32(buf, eocd + 16)? as usize;

    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if read_u32(buf, p)? != 0x0201_4b50 {
            return Err("Error: npz: merkezi dizin bozuk".to_string());
        }
        let method = read_u16(buf, p + 10)?;
        let comp_size = read_u32(buf, p + 20)? as usize;
        let name_len = read_u16(buf, p + 28)? as usize;
        let extra_len = read_u16(buf, p + 30)? as usize;
        let comment_len = read_u16(buf, p + 32)? as usize;
        let local_off = read_u32(buf, p + 42)? as usize;
        let name_start = p
            .checked_add(46)
            .ok_or_else(|| "Error: npz: merkezi dizin bozuk".to_string())?;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| "Error: npz: merkezi dizin bozuk".to_string())?;
        if name_end > buf.len() {
            return Err("Error: npz: merkezi dizin bozuk".to_string());
        }
        let name = String::from_utf8_lossy(&buf[name_start..name_end]).into_owned();
        if read_u32(buf, local_off)? != 0x0403_4b50 {
            return Err("Error: npz: yerel başlık bozuk".to_string());
        }
        let l_name_len = read_u16(buf, local_off + 26)? as usize;
        let l_extra_len = read_u16(buf, local_off + 28)? as usize;
        let data_start = local_off
            .checked_add(30)
            .and_then(|v| v.checked_add(l_name_len))
            .and_then(|v| v.checked_add(l_extra_len))
            .ok_or_else(|| "Error: npz: yerel başlık bozuk".to_string())?;
        let data_end = data_start
            .checked_add(comp_size)
            .ok_or_else(|| "Error: npz: yerel başlık bozuk".to_string())?;
        if data_end > buf.len() {
            return Err("Error: npz: yerel başlık bozuk".to_string());
        }
        let raw = &buf[data_start..data_end];
        let bytes = match method {
            0 => {
                if raw.len() > MAX_DECOMPRESSED_ENTRY_BYTES {
                    return Err("Error: npz: giriş boyutu sınırı aşıldı".to_string());
                }
                raw.to_vec()
            }
            8 => {
                let mut decoder =
                    DeflateDecoder::new(raw).take((MAX_DECOMPRESSED_ENTRY_BYTES as u64) + 1);
                let mut decompressed = Vec::new();
                decoder
                    .read_to_end(&mut decompressed)
                    .map_err(|err| format!("Error: npz: deflate hatası: {err}"))?;
                if decompressed.len() > MAX_DECOMPRESSED_ENTRY_BYTES {
                    return Err("Error: npz: giriş boyutu sınırı aşıldı".to_string());
                }
                decompressed
            }
            other => return Err(format!("Error: npz: bilinmeyen sıkıştırma yöntemi {other}")),
        };
        out.push((name, bytes));
        p = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| "Error: npz: merkezi dizin bozuk".to_string())?;
    }
    Ok(out)
}

fn extract_quoted_field<'a>(header: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("'{key}'");
    let idx = header.find(&needle)?;
    let rest = &header[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    let after_open = after_colon.strip_prefix('\'')?;
    let close = after_open.find('\'')?;
    Some(&after_open[..close])
}

fn extract_shape(header: &str) -> Vec<usize> {
    let Some(idx) = header.find("'shape'") else {
        return Vec::new();
    };
    let rest = &header[idx + "'shape'".len()..];
    let Some(open) = rest.find('(') else {
        return Vec::new();
    };
    let after_open = &rest[open + 1..];
    let Some(close) = after_open.find(')') else {
        return Vec::new();
    };
    after_open[..close]
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<usize>().ok())
        .collect()
}

/// Parse a NumPy `.npy` v1/v2 buffer (`<f4` or `<f8`, C-order).
pub fn parse_npy(buf: &[u8]) -> Result<NpyArray, String> {
    if buf.len() < 10
        || !(buf[0] == 0x93
            && buf[1] == 0x4e
            && buf[2] == 0x55
            && buf[3] == 0x4d
            && buf[4] == 0x50
            && buf[5] == 0x59)
    {
        return Err("Error: npy: imza hatalı".to_string());
    }
    let major = buf[6];
    let (header_len, header_start) = match major {
        1 => (read_u16(buf, 8)? as usize, 10usize),
        2 | 3 => (read_u32(buf, 8)? as usize, 12usize),
        other => return Err(format!("Error: npy: desteklenmeyen sürüm {other}")),
    };
    let offset = header_start
        .checked_add(header_len)
        .ok_or_else(|| "Error: npy: başlık uzunluğu hatalı".to_string())?;
    if offset > buf.len() {
        return Err("Error: npy: başlık uzunluğu hatalı".to_string());
    }
    let header = String::from_utf8_lossy(&buf[header_start..offset]);
    let descr = extract_quoted_field(&header, "descr").unwrap_or("");
    if let Some(fi) = header.find("'fortran_order'") {
        let after = header[fi + "'fortran_order'".len()..].trim_start();
        if let Some(after_colon) = after.strip_prefix(':')
            && after_colon.trim_start().starts_with("True")
        {
            return Err("Error: npy: Fortran sırası desteklenmiyor".to_string());
        }
    }
    let shape = extract_shape(&header);
    let count: usize = shape
        .iter()
        .try_fold(1usize, |acc, &d| acc.checked_mul(d))
        .ok_or_else(|| "Error: npy: şekil taşması".to_string())?;
    let payload = &buf[offset..];

    if descr == "<f4" {
        let byte_len = count
            .checked_mul(4)
            .ok_or_else(|| "Error: npy: veri boyutu taşması".to_string())?;
        if payload.len() < byte_len {
            return Err("Error: npy: veri eksik".to_string());
        }
        let mut out = Vec::with_capacity(count);
        for &chunk in payload[..byte_len].as_chunks::<4>().0 {
            out.push(f32::from_le_bytes(chunk));
        }
        Ok(NpyArray {
            data: NpyData::F32(out),
            shape,
        })
    } else if descr == "<f8" {
        let byte_len = count
            .checked_mul(8)
            .ok_or_else(|| "Error: npy: veri boyutu taşması".to_string())?;
        if payload.len() < byte_len {
            return Err("Error: npy: veri eksik".to_string());
        }
        let mut out = Vec::with_capacity(count);
        for &chunk in payload[..byte_len].as_chunks::<8>().0 {
            out.push(f64::from_le_bytes(chunk));
        }
        Ok(NpyArray {
            data: NpyData::F64(out),
            shape,
        })
    } else {
        Err(format!("Error: npy: desteklenmeyen dtype {descr}"))
    }
}

fn to_f64_vec(data: NpyData) -> Vec<f64> {
    match data {
        NpyData::F64(v) => v,
        NpyData::F32(v) => v.into_iter().map(f64::from).collect(),
    }
}

fn to_f32_vec(data: NpyData) -> Vec<f32> {
    match data {
        NpyData::F32(v) => v,
        NpyData::F64(v) => v.into_iter().map(|x| x as f32).collect(),
    }
}

fn find_entry<'a>(entries: &'a [(String, Vec<u8>)], name: &str) -> Result<&'a [u8], String> {
    entries
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_slice())
        .ok_or_else(|| format!("Error: npz: {name} bulunamadı"))
}

impl ModelTables {
    /// Load `fbank.npz` + `passes.npz` tables matching `DuyuCore.loadModelTables`.
    pub fn from_npz(fbank_npz: &[u8], passes_npz: &[u8]) -> Result<Self, String> {
        let zf = unzip_entries(fbank_npz)?;
        let zp = unzip_entries(passes_npz)?;
        let win = parse_npy(find_entry(&zf, "window.npy")?)?;
        let mel = parse_npy(find_entry(&zf, "mel.npy")?)?;
        let gates = parse_npy(find_entry(&zp, "gates.npy")?)?;
        let embed = parse_npy(find_entry(&zp, "pass_embed.npy")?)?;

        if mel.shape.len() < 2 || embed.shape.len() < 2 {
            return Err("Error: npz: geçersiz matris boyutu".to_string());
        }

        Ok(Self {
            window: to_f64_vec(win.data),
            mel: to_f64_vec(mel.data),
            mel_rows: mel.shape[0],
            mel_cols: mel.shape[1],
            gates: to_f32_vec(gates.data),
            pass_embed: to_f32_vec(embed.data),
            pass_count: embed.shape[0],
            pass_dim: embed.shape[1],
        })
    }
}
