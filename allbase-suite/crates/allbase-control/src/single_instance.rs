use tokio::sync::mpsc;

/// Pesan IPC single-instance untuk menampilkan/menyembunyikan pop-up Control Center secara instan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleSignal {
    ToggleVisibility,
}

#[cfg(unix)]
mod platform {
    use std::path::PathBuf;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{UnixListener, UnixStream};
    use tokio::sync::mpsc;

    use super::ToggleSignal;

    fn socket_path() -> PathBuf {
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
            && !dir.is_empty()
        {
            return PathBuf::from(dir).join("allbase-control.sock");
        }
        std::env::temp_dir().join("allbase-control.sock")
    }

    pub async fn try_signal_existing_instance() -> bool {
        let path = socket_path();
        if let Ok(mut stream) = UnixStream::connect(&path).await {
            let _ = stream.write_all(b"toggle\n").await;
            let _ = stream.shutdown().await;
            return true;
        }
        false
    }

    pub async fn spawn_toggle_listener(tx: mpsc::Sender<ToggleSignal>) {
        let path = socket_path();
        let _ = tokio::fs::remove_file(&path).await;
        let Ok(listener) = UnixListener::bind(&path) else {
            return;
        };

        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 32];
                let _ = stream.read(&mut buf).await;
                let _ = tx.send(ToggleSignal::ToggleVisibility).await;
            }
        });
    }
}

#[cfg(not(unix))]
mod platform {
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::mpsc;

    use super::ToggleSignal;

    fn port_file_path() -> PathBuf {
        std::env::temp_dir().join("allbase-control.port")
    }

    pub async fn try_signal_existing_instance() -> bool {
        let path = port_file_path();
        let Ok(raw) = tokio::fs::read_to_string(&path).await else {
            return false;
        };
        let Ok(port) = raw.trim().parse::<u16>() else {
            return false;
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        if let Ok(mut stream) = TcpStream::connect(addr).await {
            let _ = stream.write_all(b"toggle\n").await;
            let _ = stream.shutdown().await;
            return true;
        }
        false
    }

    pub async fn spawn_toggle_listener(tx: mpsc::Sender<ToggleSignal>) {
        let Ok(listener) = TcpListener::bind("127.0.0.1:0").await else {
            return;
        };
        if let Ok(local_addr) = listener.local_addr() {
            let _ = tokio::fs::write(port_file_path(), format!("{}\n", local_addr.port())).await;
        }

        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 32];
                let _ = stream.read(&mut buf).await;
                let _ = tx.send(ToggleSignal::ToggleVisibility).await;
            }
        });
    }
}

/// Mencoba mengirim perintah toggle ke instance `allbase-control` yang sedang berjalan.
/// Mengembalikan `true` jika berhasil (instance baru cukup langsung keluar).
pub async fn try_signal_existing_instance() -> bool {
    platform::try_signal_existing_instance().await
}

/// Menyalakan listener single-instance agar panggilan `allbase-control --toggle` berikutnya instan.
pub async fn spawn_toggle_listener(tx: mpsc::Sender<ToggleSignal>) {
    platform::spawn_toggle_listener(tx).await;
}
