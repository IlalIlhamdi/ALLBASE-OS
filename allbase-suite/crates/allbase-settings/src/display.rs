use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayOutput {
    pub name: String,
    pub connected: bool,
    pub primary: bool,
    pub active_mode: Option<String>,
    pub resolutions: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectorMode {
    LaptopOnly,
    Duplicate,
    Extend,
    ExternalOnly,
}

impl ProjectorMode {
    #[must_use]
    pub const fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Duplicate,
            2 => Self::Extend,
            3 => Self::ExternalOnly,
            _ => Self::LaptopOnly,
        }
    }

    #[must_use]
    pub const fn label_id(self) -> &'static str {
        match self {
            Self::LaptopOnly => "Hanya Layar Laptop",
            Self::Duplicate => "Duplikat",
            Self::Extend => "Perluas",
            Self::ExternalOnly => "Hanya Layar Eksternal",
        }
    }
}

#[must_use]
pub fn is_valid_output_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[must_use]
pub fn is_valid_resolution(res: &str) -> bool {
    if let Some((w, h)) = res.split_once('x') {
        return w.parse::<u32>().is_ok_and(|v| (640..=7680).contains(&v))
            && h.parse::<u32>().is_ok_and(|v| (480..=4320).contains(&v));
    }
    false
}

#[must_use]
pub fn is_internal_panel(output_name: &str) -> bool {
    let lower = output_name.to_ascii_lowercase();
    lower.starts_with("edp") || lower.starts_with("lvds") || lower.starts_with("dsi")
}

/// Mem-parse keluaran `xrandr --query` secara aman untuk mendeteksi layar terhubung & resolusi.
#[must_use]
pub fn parse_xrandr_output(stdout: &str) -> Vec<DisplayOutput> {
    let mut outputs: Vec<DisplayOutput> = Vec::new();

    for line in stdout.lines() {
        if line.starts_with("Screen ") || line.trim().is_empty() {
            continue;
        }

        if !line.starts_with(' ') && !line.starts_with('\t') {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && (parts[1] == "connected" || parts[1] == "disconnected") {
                let name = parts[0].to_string();
                let connected = parts[1] == "connected";
                let primary = parts.contains(&"primary");
                outputs.push(DisplayOutput {
                    name,
                    connected,
                    primary,
                    active_mode: None,
                    resolutions: Vec::new(),
                });
            }
            continue;
        }

        if let Some(current) = outputs.last_mut()
            && current.connected
        {
            let trimmed = line.trim();
            if let Some(mode_token) = trimmed.split_whitespace().next()
                && is_valid_resolution(mode_token)
            {
                let res = mode_token.to_string();
                if !current.resolutions.contains(&res) {
                    current.resolutions.push(res.clone());
                }
                if trimmed.contains('*') {
                    current.active_mode = Some(res);
                }
            }
        }
    }

    outputs
}

/// Menyusun argumen terpisah aman `xrandr` untuk 4 mode proyektor ala `Win + P` (tanpa `sh -c`).
pub fn build_projector_xrandr_args(
    outputs: &[DisplayOutput],
    mode: ProjectorMode,
) -> Result<Vec<String>, String> {
    let connected: Vec<&DisplayOutput> = outputs.iter().filter(|o| o.connected).collect();
    if connected.is_empty() {
        return Err("Belum ada layar yang terdeteksi.".into());
    }

    let internal = connected
        .iter()
        .copied()
        .find(|o| is_internal_panel(&o.name))
        .unwrap_or(connected[0]);
    let external = connected
        .iter()
        .copied()
        .find(|o| o.name != internal.name);

    if !is_valid_output_name(&internal.name) {
        return Err("Nama layar utama tidak valid.".into());
    }

    match mode {
        ProjectorMode::LaptopOnly => {
            let mut args = vec![
                "--output".into(),
                internal.name.clone(),
                "--auto".into(),
                "--primary".into(),
            ];
            if let Some(ext) = external {
                if !is_valid_output_name(&ext.name) {
                    return Err("Nama layar eksternal tidak valid.".into());
                }
                args.extend(["--output".into(), ext.name.clone(), "--off".into()]);
            }
            Ok(args)
        }
        ProjectorMode::Duplicate => {
            let Some(ext) = external else {
                return Err("Sambungkan proyektor atau monitor eksternal terlebih dahulu.".into());
            };
            if !is_valid_output_name(&ext.name) {
                return Err("Nama layar eksternal tidak valid.".into());
            }
            Ok(vec![
                "--output".into(),
                internal.name.clone(),
                "--auto".into(),
                "--primary".into(),
                "--output".into(),
                ext.name.clone(),
                "--auto".into(),
                "--same-as".into(),
                internal.name.clone(),
            ])
        }
        ProjectorMode::Extend => {
            let Some(ext) = external else {
                return Err("Sambungkan proyektor atau monitor eksternal terlebih dahulu.".into());
            };
            if !is_valid_output_name(&ext.name) {
                return Err("Nama layar eksternal tidak valid.".into());
            }
            Ok(vec![
                "--output".into(),
                internal.name.clone(),
                "--auto".into(),
                "--primary".into(),
                "--output".into(),
                ext.name.clone(),
                "--auto".into(),
                "--right-of".into(),
                internal.name.clone(),
            ])
        }
        ProjectorMode::ExternalOnly => {
            let Some(ext) = external else {
                return Err("Sambungkan proyektor atau monitor eksternal terlebih dahulu.".into());
            };
            if !is_valid_output_name(&ext.name) {
                return Err("Nama layar eksternal tidak valid.".into());
            }
            Ok(vec![
                "--output".into(),
                ext.name.clone(),
                "--auto".into(),
                "--primary".into(),
                "--output".into(),
                internal.name.clone(),
                "--off".into(),
            ])
        }
    }
}

/// Menyusun argumen aman `xrandr --output <name> --mode <WxH>`.
pub fn build_resolution_xrandr_args(
    output_name: &str,
    resolution: &str,
) -> Result<Vec<String>, String> {
    if !is_valid_output_name(output_name) {
        return Err("Nama layar tidak valid.".into());
    }
    if !is_valid_resolution(resolution) {
        return Err("Format resolusi layar tidak valid.".into());
    }
    Ok(vec![
        "--output".into(),
        output_name.to_string(),
        "--mode".into(),
        resolution.to_string(),
    ])
}

pub async fn read_displays_async() -> Vec<DisplayOutput> {
    if let Ok(out) = Command::new("xrandr").arg("--query").output().await
        && out.status.success()
    {
        return parse_xrandr_output(&String::from_utf8_lossy(&out.stdout));
    }
    Vec::new()
}

pub async fn apply_projector_mode_async(
    outputs: &[DisplayOutput],
    mode: ProjectorMode,
) -> Result<(), String> {
    let args = build_projector_xrandr_args(outputs, mode)?;
    let status = Command::new("xrandr")
        .args(&args)
        .status()
        .await
        .map_err(|_| "Pengaturan layar belum tersedia pada perangkat ini.".to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Perubahan mode layar belum dapat diterapkan.".into())
    }
}

pub async fn apply_resolution_async(output_name: &str, resolution: &str) -> Result<(), String> {
    let args = build_resolution_xrandr_args(output_name, resolution)?;
    let status = Command::new("xrandr")
        .args(&args)
        .status()
        .await
        .map_err(|_| "Pengaturan resolusi belum tersedia pada perangkat ini.".to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Resolusi yang dipilih belum didukung layar ini.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_XRANDR: &str = "\
Screen 0: minimum 320 x 200, current 3286 x 1080, maximum 16384 x 16384
eDP-1 connected primary 1366x768+0+0 (normal left inverted right x axis y axis) 309mm x 174mm
   1366x768      60.00*+
   1280x720      60.00
   1024x768      60.00
HDMI-1 connected 1920x1080+1366+0 (normal left inverted right x axis y axis) 527mm x 296mm
   1920x1080     60.00*+  50.00
   1280x720      60.00
DP-1 disconnected (normal left inverted right x axis y axis)
";

    #[test]
    fn parses_xrandr_connected_outputs_resolutions_and_active_modes() {
        let parsed = parse_xrandr_output(SAMPLE_XRANDR);
        assert_eq!(parsed.len(), 3);

        assert_eq!(parsed[0].name, "eDP-1");
        assert!(parsed[0].connected);
        assert!(parsed[0].primary);
        assert_eq!(parsed[0].active_mode.as_deref(), Some("1366x768"));
        assert_eq!(parsed[0].resolutions, vec!["1366x768", "1280x720", "1024x768"]);

        assert_eq!(parsed[1].name, "HDMI-1");
        assert!(parsed[1].connected);
        assert_eq!(parsed[1].active_mode.as_deref(), Some("1920x1080"));

        assert_eq!(parsed[2].name, "DP-1");
        assert!(!parsed[2].connected);
    }

    #[test]
    fn builds_all_four_win_p_projector_modes_safely() -> Result<(), String> {
        let outputs = parse_xrandr_output(SAMPLE_XRANDR);

        let laptop = build_projector_xrandr_args(&outputs, ProjectorMode::LaptopOnly)?;
        assert!(laptop.contains(&"--off".to_string()));
        assert!(laptop.contains(&"HDMI-1".to_string()));

        let dup = build_projector_xrandr_args(&outputs, ProjectorMode::Duplicate)?;
        assert!(dup.contains(&"--same-as".to_string()));

        let ext = build_projector_xrandr_args(&outputs, ProjectorMode::Extend)?;
        assert!(ext.contains(&"--right-of".to_string()));

        let ext_only = build_projector_xrandr_args(&outputs, ProjectorMode::ExternalOnly)?;
        assert_eq!(ext_only[1], "HDMI-1");
        assert_eq!(ext_only[5], "eDP-1");
        assert_eq!(ext_only[6], "--off");

        assert!(build_resolution_xrandr_args("eDP-1", "1366x768").is_ok());
        assert!(build_resolution_xrandr_args("eDP-1; sh", "1366x768").is_err());
        assert!(build_resolution_xrandr_args("eDP-1", "bad").is_err());
        Ok(())
    }
}
