use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::Mutex;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, interface};

use crate::picom::apply_picom_mode;
use crate::runtime_state::{RuntimeAdaptiveState, write_runtime_state_atomic};
use crate::state_machine::{AdaptiveStateMachine, OverrideMode, SystemMetrics};

pub const DBUS_SERVICE_NAME: &str = "id.my.allbase.Adaptive";
pub const DBUS_OBJECT_PATH: &str = "/id/my/allbase/Adaptive";

pub struct SharedDaemonState {
    pub state_machine: AdaptiveStateMachine,
    pub last_metrics: SystemMetrics,
    pub dry_run: bool,
    pub runtime_path: PathBuf,
}

pub struct AdaptiveDbusInterface {
    pub shared: Arc<Mutex<SharedDaemonState>>,
}

#[allow(clippy::unwrap_used, clippy::expect_used)]
#[interface(name = "id.my.allbase.Adaptive")]
impl AdaptiveDbusInterface {
    #[zbus(property)]
    async fn current_mode(&self) -> String {
        self.shared
            .lock()
            .await
            .state_machine
            .current_mode()
            .as_str()
            .to_string()
    }

    #[zbus(property)]
    async fn override_mode(&self) -> String {
        self.shared
            .lock()
            .await
            .state_machine
            .override_mode()
            .as_str()
            .to_string()
    }

    #[zbus(property)]
    async fn ram_percent(&self) -> f64 {
        self.shared.lock().await.last_metrics.ram_pct
    }

    #[zbus(property)]
    async fn swap_percent(&self) -> f64 {
        self.shared.lock().await.last_metrics.swap_pct
    }

    #[zbus(property)]
    async fn cpu_percent(&self) -> f64 {
        self.shared.lock().await.last_metrics.cpu_pct
    }

    async fn set_override_mode(
        &self,
        mode: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<String> {
        let Some(parsed) = OverrideMode::parse_label(mode) else {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "mode override tidak dikenal: '{mode}' (gunakan auto|force_aesthetic|force_performance)"
            )));
        };

        let (transition, snapshot, dry_run, runtime_path) = {
            let mut guard = self.shared.lock().await;
            let changed = guard.state_machine.set_override(parsed, Instant::now());
            let snap = RuntimeAdaptiveState::from_snapshot(
                guard.state_machine.current_mode(),
                guard.state_machine.override_mode(),
                guard.last_metrics,
            );
            (
                changed,
                snap,
                guard.dry_run,
                guard.runtime_path.clone(),
            )
        };

        let _ = write_runtime_state_atomic(&runtime_path, &snapshot).await;

        if let Some(new_mode) = transition {
            let _ = apply_picom_mode(new_mode, dry_run).await;
            let _ = Self::mode_changed(&emitter, new_mode.as_str(), "manual_override").await;
        }

        Ok(snapshot.current_mode.as_str().to_string())
    }

    #[zbus(signal)]
    pub async fn mode_changed(
        emitter: &SignalEmitter<'_>,
        new_mode: &str,
        reason: &str,
    ) -> zbus::Result<()>;
}

/// Mendaftarkan service D-Bus session bus `id.my.allbase.Adaptive` bila session bus tersedia.
pub async fn try_start_dbus_service(shared: Arc<Mutex<SharedDaemonState>>) -> Option<Connection> {
    let conn = Connection::session().await.ok()?;
    conn.object_server()
        .at(DBUS_OBJECT_PATH, AdaptiveDbusInterface { shared })
        .await
        .ok()?;
    conn.request_name(DBUS_SERVICE_NAME).await.ok()?;
    Some(conn)
}
