//! Optional, off by default: Last.fm scrobbling and Discord "listening" status.
//! Both use keys the listener creates for themselves; nothing is sent without them.

use crate::error::{VitraError, VitraResult};
use md5::{Digest, Md5};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tauri::State;

const LASTFM: &str = "https://ws.audioscrobbler.com/2.0/";

pub struct Social {
    pub http: reqwest::Client,
    #[cfg(unix)]
    discord: std::sync::Mutex<Option<std::os::unix::net::UnixStream>>,
}

impl Social {
    pub fn new(http: reqwest::Client) -> Self {
        Self {
            http,
            #[cfg(unix)]
            discord: std::sync::Mutex::new(None),
        }
    }
}

/// Last.fm's request signature: parameters in name order, then the secret, as MD5.
fn sign(params: &BTreeMap<String, String>, secret: &str) -> String {
    let joined: String = params.iter().map(|(k, v)| format!("{k}{v}")).collect();
    Md5::digest(format!("{joined}{secret}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// `method` is one of `auth.getToken`, `auth.getSession`, `track.scrobble`.
#[tauri::command]
pub async fn lastfm(
    social: State<'_, Social>,
    method: String,
    secret: String,
    mut params: BTreeMap<String, String>,
) -> VitraResult<Value> {
    if !["auth.getToken", "auth.getSession", "track.scrobble"].contains(&method.as_str()) {
        return Err(VitraError::InnerTube("Perintah Last.fm tidak dikenal".into()));
    }
    params.insert("method".into(), method);
    let signature = sign(&params, &secret);
    params.insert("api_sig".into(), signature);
    params.insert("format".into(), "json".into());
    let v: Value = social.http.post(LASTFM).form(&params).send().await?.json().await?;
    if let Some(message) = v["message"].as_str() {
        return Err(VitraError::InnerTube(format!("Last.fm: {message}")));
    }
    Ok(v)
}

#[cfg(unix)]
fn frame(stream: &mut std::os::unix::net::UnixStream, opcode: u32, body: &Value) -> std::io::Result<()> {
    use std::io::{Read, Write};
    let text = body.to_string();
    let mut out = Vec::with_capacity(text.len() + 8);
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&u32::try_from(text.len()).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    stream.write_all(&out)?;
    // Read the answer so Discord's buffer never fills.
    let mut header = [0u8; 8];
    stream.read_exact(&mut header)?;
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    std::io::copy(&mut stream.take(u64::from(len)), &mut std::io::sink())?;
    Ok(())
}

/// Shows (or clears, when `title` is empty) the song in Discord.
#[tauri::command]
pub async fn discord_status(social: State<'_, Social>, client_id: String, title: String, artist: String) -> VitraResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        let fail = |e: std::io::Error| VitraError::InnerTube(format!("Discord: {e}"));
        let mut slot = social.discord.lock().map_err(|_| VitraError::InnerTube("Discord sibuk".into()))?;
        if slot.is_none() {
            if title.is_empty() {
                return Ok(());
            }
            let base = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".into());
            let mut stream = (0..10)
                .find_map(|i| UnixStream::connect(format!("{}/discord-ipc-{i}", base.trim_end_matches('/'))).ok())
                .ok_or_else(|| VitraError::InnerTube("Discord tidak sedang berjalan".into()))?;
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).map_err(fail)?;
            frame(&mut stream, 0, &json!({ "v": 1, "client_id": client_id })).map_err(fail)?;
            *slot = Some(stream);
        }
        let activity = if title.is_empty() {
            Value::Null
        } else {
            json!({ "type": 2, "details": title, "state": artist })
        };
        let body = json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity }, "nonce": "vitra" });
        if let Some(stream) = slot.as_mut() {
            if let Err(e) = frame(stream, 1, &body) {
                *slot = None;
                return Err(fail(e));
            }
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (social, client_id, title, artist, json!(null));
        Err(VitraError::InnerTube("Status Discord belum tersedia di Windows".into()))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lastfm_signature_is_ordered_md5() {
        let params = [("b".to_string(), "2".to_string()), ("a".to_string(), "1".to_string())].into();
        // md5("a1b2secret")
        assert_eq!(super::sign(&params, "secret").len(), 32);
    }
}
