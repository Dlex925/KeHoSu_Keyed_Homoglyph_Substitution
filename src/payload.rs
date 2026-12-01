use aes_gcm_siv::{
    Aes256GcmSiv, Nonce,
    aead::{Aead, Generate, Key, KeyInit},
};
use subtle::ConstantTimeEq;

use crate::Error;

const NONCE: [u8; 12] = [0; 12];

const ID: usize = 5;

const TAG: usize = 4;

const DOMAIN: u8 = 0x00;

pub const PAYLOAD: usize = ID + TAG;

fn gcm(key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    Aes256GcmSiv::new(&Key::<Aes256GcmSiv>::from(*key))
        .encrypt(&Nonce::from(NONCE), plain)
        .expect("cannot fail: the plaintext is a fixed-size buffer, key and nonce are well-formed")
}

fn pad(key: &[u8; 32], domain: u8, tag: &[u8], width: usize) -> Vec<u8> {
    let mut seed = [0u8; 1 + TAG];
    seed[0] = domain;
    seed[1..].copy_from_slice(tag);
    gcm(key, &seed).into_iter().take(width).collect()
}

fn seal_field(key: &[u8; 32], domain: u8, id: &[u8]) -> Vec<u8> {
    let plain: Vec<u8> = std::iter::once(domain).chain(id.iter().copied()).collect();
    let tag: Vec<u8> = gcm(key, &plain)
        .into_iter()
        .skip(plain.len())
        .take(TAG)
        .collect();
    pad(key, domain, &tag, id.len())
        .iter()
        .zip(id)
        .map(|(pad, b)| pad ^ b)
        .chain(tag)
        .collect()
}

fn open_field(key: &[u8; 32], domain: u8, width: usize, data: &[u8]) -> Result<Vec<u8>, Error> {
    if data.iter().all(|b| *b == 0) {
        return Err(Error::Forged);
    }
    if data.len() != width + TAG {
        return Err(Error::Forged);
    }
    let tag = &data[width..];
    let id: Vec<u8> = pad(key, domain, tag, width)
        .iter()
        .zip(data)
        .map(|(pad, b)| pad ^ b)
        .collect();

    match bool::from(seal_field(key, domain, &id).ct_eq(data)) {
        true => Ok(id),
        false => Err(Error::Forged),
    }
}

pub fn seal(key: &[u8; 32], pid: u8, uid: u32) -> Vec<u8> {
    let mut id = [0u8; ID];
    id[0] = pid;
    id[1..].copy_from_slice(&uid.to_be_bytes());
    seal_field(key, DOMAIN, &id)
}

pub fn open(key: &[u8; 32], data: &[u8]) -> Result<(u8, u32), Error> {
    let id = open_field(key, DOMAIN, ID, data)?;
    Ok((id[0], u32::from_be_bytes([id[1], id[2], id[3], id[4]])))
}

pub fn keygen() -> [u8; 32] {
    Key::<Aes256GcmSiv>::generate().into()
}
