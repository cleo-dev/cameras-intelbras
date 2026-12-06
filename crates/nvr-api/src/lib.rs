//! Cliente do gravador Intelbras (base Dahua): API HTTP oficial (CGI) com Digest
//! e montagem das URLs RTSP. Isola o acesso ao gravador numa camada própria,
//! para que mudanças de firmware fiquem contidas aqui.

mod client;
mod digest;
pub mod kv;
pub mod model;
pub mod rtsp;

pub use client::{NvrClient, NvrConfig, NvrError};
pub use model::{Channel, EncodeInfo, StreamFormat};
pub use rtsp::{Subtype, redact, rtsp_url};
