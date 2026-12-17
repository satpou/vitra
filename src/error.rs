use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VitraError {
    #[error("Login dibatalkan oleh pengguna.")]
    LoginCancelled,

    #[error("Google menolak login di WebView (\"This browser or app may not be secure\").")]
    GoogleRejected,

    #[error("Login Google gagal: {0}")]
    Auth(String),

    #[error("Penyimpanan Keychain gagal: {0}")]
    Keychain(String),

    #[error("Permintaan jaringan gagal: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Gagal membaca respons server: {0}")]
    Json(#[from] serde_json::Error),

    #[error("InnerTube error: {0}")]
    InnerTube(String),

    #[error("Operasi I/O gagal: {0}")]
    Io(#[from] std::io::Error),

    #[error("Sesi belum login. Silakan masuk dengan Google terlebih dahulu.")]
    NotAuthenticated,
}

impl Serialize for VitraError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type VitraResult<T> = Result<T, VitraError>;
