use wasm_bindgen::prelude::wasm_bindgen;

fn key(hex: &str) -> Result<[u8; 32], String> {
    hex::decode(hex.trim())
        .ok()
        .and_then(|k| <[u8; 32]>::try_from(k).ok())
        .ok_or_else(|| super::Error::BadKey.to_string())
}

#[wasm_bindgen]
pub fn keygen() -> String {
    hex::encode(super::keygen())
}

#[wasm_bindgen]
pub fn embed(key_hex: &str, pid: u8, uid: u32, text: &str) -> Result<String, String> {
    super::embed(&key(key_hex)?, pid, uid, text).map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn extract(key_hex: &str, text: &str) -> Result<String, String> {
    let (pid, uid) = super::extract(&key(key_hex)?, text).map_err(|e| e.to_string())?;
    Ok(format!("pid={pid} uid={uid}"))
}

#[wasm_bindgen]
pub fn strip(text: &str) -> String {
    super::skeleton(text)
}

#[wasm_bindgen]
pub fn capacity(text: &str) -> String {
    let carriers = super::carrier_count(text);
    format!("{carriers} carriers, {carriers} bits")
}
