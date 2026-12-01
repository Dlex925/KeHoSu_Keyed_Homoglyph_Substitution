mod carriers;
mod error;
mod fountain;
mod payload;
mod pipeline;
mod placement;

pub mod analysis;

#[cfg(target_arch = "wasm32")]
mod browser;

pub use carriers::{TABLE, carrier_count, embed_digits, extract_digits, row_of, skeleton};
pub use error::Error;
pub use fountain::{fountain_decode, fountain_encode};
pub use payload::{PAYLOAD, keygen, open, seal};
pub use pipeline::{embed, extract, extract_queries};
pub use placement::{SYMBOLS, context, contexts, index_of, sentences, stable_carrier_count};
