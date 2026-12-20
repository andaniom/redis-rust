use crate::models::SshConfig;
use anyhow::{Context, Result, anyhow, bail};
use dashmap::DashMap;
use russh::client;
use russh::keys::{PrivateKeyWithHashAlg, load_secret_key, ssh_key};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

struct SshClientHandler;

impl client::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &ssh_key::PublicKey,
    ) -> std::result::Result<bool, Self::Error> {
        Ok(true)
    }
}

struct ActiveTunnel {
    local_port: u16,
    cancel: CancellationToken,
    child: Option<Arc<Mutex<tokio::process::Child>>>,
}

#[derive(Default)]
pub struct SshTunnelManager {
    tunnels: DashMap<String, ActiveTunnel>,
}

impl SshTunnelManager {
    pub fn new() -> Self {
        Self {
            tunnels: DashMap::new(),
        }
    }

    pub fn local_port(&self, conn_id: &str) -> Option<u16> {
        self.tunnels.get(conn_id).map(|t| t.local_port)
    }

    pub async fn close_tunnel(&self, conn_id: &str) {
        if let Some((_, tunnel)) = self.tunnels.remove(conn_id) {
            tunnel.cancel.cancel();
            if let Some(child_arc) = tunnel.child {
                let mut child = child_arc.lock().await;
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
        }
    }

    pub async fn open_tunnel(
        &self,
        conn_id: &str,
        ssh: &SshConfig,
        target_host: &str,
        target_port: u16,
    ) -> Result<u16> {
        self.close_tunnel(conn_id).await;

        if ssh.host.trim().is_empty() || ssh.username.trim().is_empty() {
            bail!("SSH host and username are required");
        }

        let timeout = Duration::from_secs(ssh.timeout_secs.max(5));
        let russh_res = tokio::time::timeout(
            timeout,
            self.open_russh_tunnel(ssh, target_host, target_port),
        )
        .await;

        match russh_res {
            Ok(Ok(tunnel)) => {
                let port = tunnel.local_port;
                self.tunnels.insert(conn_id.to_string(), tunnel);
                Ok(port)
            }
            Ok(Err(russh_err)) => {
                // Fallback to system `ssh -N -L` when agent/OpenSSH config/key format requires it
                if ssh.use_ssh_agent || ssh.private_key_path.is_some() {
                    match self
                        .open_openssh_fallback(ssh, target_host, target_port, timeout)
                        .await
                    {
                        Ok(tunnel) => {
                            let port = tunnel.local_port;
                            self.tunnels.insert(conn_id.to_string(), tunnel);
                            Ok(port)
                        }
                        Err(fallback_err) => Err(anyhow!(
                            "SSH tunnel failed (russh: {russh_err}; openssh fallback: {fallback_err})"
                        )),
                    }
                } else {
                    Err(russh_err)
                }
            }
            Err(_) => Err(anyhow!(
                "SSH connection to {}:{} timed out after {}s",
                ssh.host,
                ssh.port,
                timeout.as_secs()
            )),
        }
    }

    async fn open_russh_tunnel(
        &self,
        ssh: &SshConfig,
        target_host: &str,
        target_port: u16,
    ) -> Result<ActiveTunnel> {
        let config = Arc::new(client::Config {
            inactivity_timeout: Some(Duration::from_secs(600)),
            keepalive_interval: Some(Duration::from_secs(30)),
            ..Default::default()
        });

        let mut session = client::connect(config, (ssh.host.as_str(), ssh.port), SshClientHandler)
            .await
            .with_context(|| format!("Failed to connect SSH to {}:{}", ssh.host, ssh.port))?;

        let mut authenticated = false;

        // 1. Try SSH Agent if requested
        if ssh.use_ssh_agent {
            if let Ok(mut agent) = russh::keys::agent::client::AgentClient::connect_env().await {
                if let Ok(identities) = agent.request_identities().await {
                    let rsa_hash = session
                        .best_supported_rsa_hash()
                        .await
                        .ok()
                        .flatten()
                        .flatten();
                    for id in identities {
                        let alg = match id.algorithm() {
                            ssh_key::Algorithm::Rsa { .. } => rsa_hash,
                            _ => None,
                        };
                        if let Ok(res) = session
                            .authenticate_publickey_with(&ssh.username, id, alg, &mut agent)
                            .await
                        {
                            if res.success() {
                                authenticated = true;
                                break;
                            }
                        }
                    }
                }
            }
        }

        // 2. Try private key file
        if !authenticated {
            if let Some(key_path) = ssh
                .private_key_path
                .as_deref()
                .filter(|p| !p.trim().is_empty())
            {
                let expanded = expand_tilde(key_path);
                let key = load_secret_key(&expanded, ssh.passphrase.as_deref())
                    .with_context(|| format!("Failed to load SSH key {}", expanded.display()))?;
                let rsa_hash = session
                        .best_supported_rsa_hash()
                        .await
                        .ok()
                        .flatten()
                        .flatten();
                let key_with_alg = PrivateKeyWithHashAlg::new(Arc::new(key), rsa_hash);
                let res = session
                    .authenticate_publickey(&ssh.username, key_with_alg)
                    .await
                    .context("SSH public key authentication failed")?;
                if res.success() {
                    authenticated = true;
                }
            }
        }

        // 3. Try password
        if !authenticated {
            if let Some(password) = ssh.password.as_deref() {
                let res = session
                    .authenticate_password(&ssh.username, password)
                    .await
                    .context("SSH password authentication failed")?;
                if res.success() {
                    authenticated = true;
                }
            }
        }

        if !authenticated {
            bail!(
                "SSH authentication failed for {}@{}:{}",
                ssh.username,
                ssh.host,
                ssh.port
            );
        }

        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .context("Failed to bind local SSH tunnel listener")?;
        let local_port = listener.local_addr()?.port();
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let session = Arc::new(session);
        let remote_host = target_host.to_string();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel_clone.cancelled() => {
                        let _ = session
                            .disconnect(russh::Disconnect::ByApplication, "Tunnel closed", "en")
                            .await;
                        break;
                    }
                    accepted = listener.accept() => {
                        let Ok((mut tcp_stream, peer_addr)) = accepted else {
                            break;
                        };
                        let sess = Arc::clone(&session);
                        let rhost = remote_host.clone();
                        let child_cancel = cancel_clone.clone();
                        tokio::spawn(async move {
                            let channel_res = sess
                                .channel_open_direct_tcpip(
                                    rhost,
                                    target_port as u32,
                                    peer_addr.ip().to_string(),
                                    peer_addr.port() as u32,
                                )
                                .await;
                            let Ok(channel) = channel_res else {
                                return;
                            };
                            let mut ssh_stream = channel.into_stream();
                            tokio::select! {
                                _ = child_cancel.cancelled() => {}
                                _ = tokio::io::copy_bidirectional(&mut tcp_stream, &mut ssh_stream) => {}
                            }
                        });
                    }
                }
            }
        });

        Ok(ActiveTunnel {
            local_port,
            cancel,
            child: None,
        })
    }

    async fn open_openssh_fallback(
        &self,
        ssh: &SshConfig,
        target_host: &str,
        target_port: u16,
        timeout: Duration,
    ) -> Result<ActiveTunnel> {
        let probe = TcpListener::bind(("127.0.0.1", 0)).await?;
        let local_port = probe.local_addr()?.port();
        drop(probe);

        let mut cmd = Command::new("ssh");
        cmd.arg("-N")
            .arg("-T")
            .arg("-o")
            .arg("ExitOnForwardFailure=yes")
            .arg("-o")
            .arg("BatchMode=yes")
            .arg("-o")
            .arg("StrictHostKeyChecking=accept-new")
            .arg("-o")
            .arg(format!("ConnectTimeout={}", timeout.as_secs()))
            .arg("-p")
            .arg(ssh.port.to_string());

        if let Some(key_path) = ssh
            .private_key_path
            .as_deref()
            .filter(|p| !p.trim().is_empty())
        {
            cmd.arg("-i").arg(expand_tilde(key_path));
        }

        cmd.arg("-L")
            .arg(format!("127.0.0.1:{local_port}:{target_host}:{target_port}"))
            .arg(format!("{}@{}", ssh.username, ssh.host))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let child = cmd
            .spawn()
            .context("Failed to spawn system `ssh` fallback binary")?;
        let child_arc = Arc::new(Mutex::new(child));

        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if TcpStream::connect(("127.0.0.1", local_port)).await.is_ok() {
                break;
            }
            {
                let mut guard = child_arc.lock().await;
                if let Some(status) = guard.try_wait()? {
                    bail!("System ssh process exited early with status {status}");
                }
            }
            if tokio::time::Instant::now() >= deadline {
                let mut guard = child_arc.lock().await;
                let _ = guard.kill().await;
                bail!("Timed out waiting for OpenSSH tunnel on port {local_port}");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let watcher_child = Arc::clone(&child_arc);
        tokio::spawn(async move {
            cancel_clone.cancelled().await;
            let mut guard = watcher_child.lock().await;
            let _ = guard.kill().await;
            let _ = guard.wait().await;
        });

        Ok(ActiveTunnel {
            local_port,
            cancel,
            child: Some(child_arc),
        })
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(stripped) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(stripped);
        }
    }
    PathBuf::from(path)
}
