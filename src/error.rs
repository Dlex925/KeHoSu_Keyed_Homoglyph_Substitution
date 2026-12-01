#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} digits do not fit in {1} carriers")]
    TooManyDigits(usize, usize),
    #[error("{0:?} has no variant {1}")]
    NoVariant(char, u32),
    #[error("U+{:04X} is a greek variant, the text is not binary", *.0 as u32)]
    NotBinary(char),
    #[error("this text addresses {0} symbols, an identifier needs {1}")]
    TooFewSymbols(usize, usize),
    #[error("the payload is not authentic")]
    Forged,
    #[error("no identifier survives in this text")]
    NotFound,
    #[error("a key file holds 32 bytes in hexadecimal")]
    BadKey,
    #[error("{0}: {1}")]
    File(String, #[source] std::io::Error),
}
