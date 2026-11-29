//! SentencePiece (`spm.model`) protobuf vocabulary parser and UTF-8 byte-fallback decoder.

use std::collections::HashMap;

fn read_varint(buf: &[u8], mut pos: usize) -> Result<(u64, usize), String> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if pos >= buf.len() {
            return Err("Error: spm: unexpected end of varint".to_string());
        }
        let b = buf[pos];
        pos += 1;
        result = result.wrapping_add(u64::from(b & 0x7f).wrapping_shl(shift));
        shift += 7;
        if (b & 0x80) == 0 || shift >= 64 {
            return Ok((result, pos));
        }
    }
}

fn parse_byte_piece(piece: &str) -> Option<u8> {
    let inner = piece.strip_prefix("<0x")?.strip_suffix('>')?;
    if inner.len() != 2 {
        return None;
    }
    u8::from_str_radix(inner, 16).ok()
}

#[derive(Debug, Clone)]
pub struct SpeechPieces {
    pub pieces: Vec<String>,
    pub types: Vec<u64>,
    byte_pieces: HashMap<usize, u8>,
}

impl SpeechPieces {
    pub fn from_bytes(buf: &[u8]) -> Result<Self, String> {
        let mut pos = 0usize;
        let mut pieces = Vec::new();
        let mut types = Vec::new();

        while pos < buf.len() {
            let (key, next_pos) = read_varint(buf, pos)?;
            pos = next_pos;
            let field = key >> 3;
            let wire = key & 7;
            match wire {
                2 => {
                    let (len, next_pos) = read_varint(buf, pos)?;
                    pos = next_pos;
                    let end = pos.saturating_add(len as usize).min(buf.len());
                    if field == 1 {
                        let mut p = pos;
                        let mut piece = String::new();
                        let mut piece_type = 1u64;
                        while p < end {
                            let (k2, np) = read_varint(buf, p)?;
                            p = np;
                            let f2 = k2 >> 3;
                            let w2 = k2 & 7;
                            match w2 {
                                2 => {
                                    let (l2, np) = read_varint(buf, p)?;
                                    p = np;
                                    let str_end = p.saturating_add(l2 as usize).min(end);
                                    if f2 == 1 {
                                        piece =
                                            String::from_utf8_lossy(&buf[p..str_end]).into_owned();
                                    }
                                    p = str_end;
                                }
                                0 => {
                                    let (v2, np) = read_varint(buf, p)?;
                                    p = np;
                                    if f2 == 3 {
                                        piece_type = v2;
                                    }
                                }
                                5 => p = p.saturating_add(4),
                                1 => p = p.saturating_add(8),
                                _ => p = end,
                            }
                        }
                        pieces.push(piece);
                        types.push(piece_type);
                    }
                    pos = end;
                }
                0 => {
                    let (_, np) = read_varint(buf, pos)?;
                    pos = np;
                }
                5 => pos = pos.saturating_add(4),
                1 => pos = pos.saturating_add(8),
                _ => break,
            }
        }

        if pieces.len() < 2 {
            return Err("Error: spm: model çözümlenemedi".to_string());
        }

        let mut byte_pieces = HashMap::new();
        for (i, piece) in pieces.iter().enumerate() {
            if let Some(byte) = parse_byte_piece(piece) {
                byte_pieces.insert(i, byte);
            }
        }

        Ok(Self {
            pieces,
            types,
            byte_pieces,
        })
    }

    pub fn decode(&self, ids: &[i32], control: &[i32]) -> String {
        let mut out = String::new();
        let mut bytes: Vec<u8> = Vec::new();

        let flush = |bytes: &mut Vec<u8>, out: &mut String| {
            if !bytes.is_empty() {
                out.push_str(&String::from_utf8_lossy(bytes));
                bytes.clear();
            }
        };

        for &id in ids {
            if id == 0 || id == 2 || id == 3 {
                continue;
            }
            if control.contains(&id) {
                continue;
            }
            if let Ok(uid) = usize::try_from(id) {
                if let Some(&b) = self.byte_pieces.get(&uid) {
                    bytes.push(b);
                    continue;
                }
                flush(&mut bytes, &mut out);
                if let Some(piece) = self.pieces.get(uid) {
                    out.push_str(piece);
                }
            } else {
                flush(&mut bytes, &mut out);
            }
        }
        flush(&mut bytes, &mut out);

        out.replace('\u{2581}', " ").trim().to_string()
    }
}
