use std::{
    collections::{BTreeSet, HashMap},
    io::BufReader,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use cosmic::iced::{Subscription, stream};
use futures::{SinkExt, StreamExt};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrivacySnapshot {
    pub mic_apps: Vec<String>,
    pub camera_apps: Vec<String>,
    pub screen_apps: Vec<String>,
}

impl PrivacySnapshot {
    pub fn any_active(&self) -> bool {
        !self.mic_apps.is_empty() || !self.camera_apps.is_empty() || !self.screen_apps.is_empty()
    }
}

/// Returns `true` when Aurora Silicon's kernel `capture_privacy` module is actively
/// rendering hardware-backed Camera/Microphone privacy dots beside the notch.
/// In that case the top bar only needs to show the Screen-Share/Recording dot (no duplicate
/// Camera/Mic dots), while the Control Center popover still shows exact app names for all three.
pub fn kernel_cam_mic_indicator_active() -> bool {
    std::fs::read_to_string("/sys/module/capture_privacy/parameters/mode")
        .ok()
        .is_some_and(|v| v.trim() != "0" && !v.trim().is_empty())
}

#[derive(Debug, Clone, Default)]
struct PwNode {
    state: String,
    media_class: String,
    node_name: String,
    app_name: String,
    node_desc: String,
    media_name: String,
    media_role: String,
    node_group: String,
    is_virtual: bool,
    is_passive: bool,
    capture_sink: bool,
}

impl PwNode {
    fn friendly_name(&self) -> String {
        for cand in [
            self.app_name.as_str(),
            self.node_desc.as_str(),
            self.media_name.as_str(),
            self.node_name.as_str(),
        ] {
            let trimmed = cand.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        "Unknown App".to_string()
    }

    fn is_internal(&self) -> bool {
        let lower_app = self.app_name.to_lowercase();
        let lower_name = self.node_name.to_lowercase();
        lower_name.starts_with("sgv2.")
            || lower_name.starts_with("aurora_camera_denoise")
            || lower_name.starts_with("alsa_")
            || self.node_group.starts_with("filter-chain-")
            || self.node_group.starts_with("sgv2.")
            || matches!(
                lower_app.as_str(),
                "aurora-camera-denoise" | "wireplumber" | "pipewire"
            )
    }

    fn is_camera_source(&self) -> bool {
        if self.media_class != "Video/Source" {
            return false;
        }
        let lower_name = self.node_name.to_lowercase();
        let lower_desc = self.node_desc.to_lowercase();
        lower_name.starts_with("v4l2_input.")
            || lower_name.starts_with("libcamera")
            || lower_name.starts_with("aurora_camera_denoise.")
            || lower_desc.contains("camera")
    }

    fn is_screen_source(&self) -> bool {
        self.media_class == "Video/Source" && !self.is_camera_source()
    }
}

#[derive(Debug, Clone, Default)]
struct PwLink {
    output_node: u64,
    input_node: u64,
    state: String,
}

fn json_str(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}

fn json_bool(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.as_str(), "true" | "1" | "yes"),
        _ => false,
    }
}

fn apply_batch(
    nodes: &mut HashMap<u64, PwNode>,
    links: &mut HashMap<u64, PwLink>,
    batch: Vec<Value>,
) {
    for obj in batch {
        let Some(id) = obj.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let info = obj.get("info");
        if info.is_none() || info.is_some_and(Value::is_null) {
            nodes.remove(&id);
            links.remove(&id);
            continue;
        }
        let info = info.unwrap();
        let obj_type = obj.get("type").and_then(Value::as_str).unwrap_or("");

        if obj_type == "PipeWire:Interface:Node" || (obj_type.is_empty() && nodes.contains_key(&id))
        {
            let entry = nodes.entry(id).or_default();
            if let Some(st) = info.get("state").and_then(Value::as_str) {
                entry.state = st.to_string();
            }
            if let Some(props) = info.get("props").and_then(Value::as_object) {
                if props.contains_key("media.class") {
                    entry.media_class = json_str(props.get("media.class"));
                }
                if props.contains_key("node.name") {
                    entry.node_name = json_str(props.get("node.name"));
                }
                if props.contains_key("application.name") {
                    entry.app_name = json_str(props.get("application.name"));
                }
                if props.contains_key("node.description") {
                    entry.node_desc = json_str(props.get("node.description"));
                }
                if props.contains_key("media.name") {
                    entry.media_name = json_str(props.get("media.name"));
                }
                if props.contains_key("media.role") {
                    entry.media_role = json_str(props.get("media.role"));
                }
                if props.contains_key("node.group") {
                    entry.node_group = json_str(props.get("node.group"));
                }
                if props.contains_key("node.virtual") {
                    entry.is_virtual = json_bool(props.get("node.virtual"));
                }
                if props.contains_key("node.passive") {
                    entry.is_passive = json_bool(props.get("node.passive"));
                }
                if props.contains_key("stream.capture.sink") {
                    entry.capture_sink = json_bool(props.get("stream.capture.sink"));
                }
            }
        } else if obj_type == "PipeWire:Interface:Link"
            || (obj_type.is_empty() && links.contains_key(&id))
        {
            let entry = links.entry(id).or_default();
            if let Some(out_id) = info.get("output-node-id").and_then(Value::as_u64) {
                entry.output_node = out_id;
            }
            if let Some(in_id) = info.get("input-node-id").and_then(Value::as_u64) {
                entry.input_node = in_id;
            }
            if let Some(st) = info.get("state").and_then(Value::as_str) {
                entry.state = st.to_string();
            }
        }
    }
}

fn compute_snapshot(
    nodes: &HashMap<u64, PwNode>,
    links: &HashMap<u64, PwLink>,
) -> PrivacySnapshot {
    let mut mic_apps = BTreeSet::new();
    let mut camera_apps = BTreeSet::new();
    let mut screen_apps = BTreeSet::new();

    for (&id, node) in nodes {
        if node.state != "running" {
            continue;
        }

        // 1. Active Microphone capture streams (strictly excluding virtual/passive/DSP chains & desktop sink monitors)
        if node.media_class == "Stream/Input/Audio"
            && !node.is_virtual
            && !node.is_passive
            && !node.capture_sink
            && !node.is_internal()
        {
            mic_apps.insert(node.friendly_name());
        }

        // 2. Active Video capture streams (distinguish Camera vs Screen Share via PipeWire graph links)
        if node.media_class == "Stream/Input/Video" && !node.is_virtual && !node.is_internal() {
            let mut matched_link = false;
            for link in links.values() {
                if link.input_node == id
                    && let Some(src) = nodes.get(&link.output_node)
                {
                    if src.is_camera_source() {
                        camera_apps.insert(node.friendly_name());
                        matched_link = true;
                    } else if src.is_screen_source() {
                        screen_apps.insert(node.friendly_name());
                        matched_link = true;
                    }
                }
            }
            if !matched_link {
                let lower_role = node.media_role.to_lowercase();
                let lower_name = format!("{} {}", node.node_name, node.media_name).to_lowercase();
                if lower_role == "screen"
                    || lower_name.contains("screen")
                    || lower_name.contains("desktop")
                    || lower_name.contains("kooha")
                    || lower_name.contains("portal")
                {
                    screen_apps.insert(node.friendly_name());
                } else {
                    camera_apps.insert(node.friendly_name());
                }
            }
        }
    }

    // 3. Hardware fallback: if a camera/screen Video/Source itself is running without a matched client stream
    if camera_apps.is_empty() {
        for node in nodes.values() {
            if node.state == "running" && node.is_camera_source() {
                camera_apps.insert(node.friendly_name());
            }
        }
    }
    if screen_apps.is_empty() {
        for node in nodes.values() {
            if node.state == "running" && node.is_screen_source() {
                screen_apps.insert("Screen Sharing".to_string());
            }
        }
    }

    PrivacySnapshot {
        mic_apps: mic_apps.into_iter().collect(),
        camera_apps: camera_apps.into_iter().collect(),
        screen_apps: screen_apps.into_iter().collect(),
    }
}

/// Event-driven PipeWire privacy subscription (0 forks, 0 polling, 0% idle CPU).
/// Runs a single resident `pw-dump -m -N -i 0` reader thread and emits updates only when
/// mic / camera / screen-share usage actually changes.
pub fn subscription() -> Subscription<PrivacySnapshot> {
    Subscription::run(|| {
        stream::channel(
            16,
            |mut output: futures::channel::mpsc::Sender<PrivacySnapshot>| async move {
                let (mut tx, mut rx) = futures::channel::mpsc::channel::<PrivacySnapshot>(16);

                thread::spawn(move || {
                    let mut last_sent = PrivacySnapshot::default();

                    loop {
                        let mut child = match Command::new("pw-dump")
                            .args(["-m", "-N", "-i", "0"])
                            .stdin(Stdio::null())
                            .stdout(Stdio::piped())
                            .stderr(Stdio::null())
                            .spawn()
                        {
                            Ok(c) => c,
                            Err(_) => {
                                thread::sleep(Duration::from_secs(5));
                                continue;
                            }
                        };

                        let Some(stdout) = child.stdout.take() else {
                            let _ = child.kill();
                            let _ = child.wait();
                            thread::sleep(Duration::from_secs(5));
                            continue;
                        };

                        let mut nodes: HashMap<u64, PwNode> = HashMap::new();
                        let mut links: HashMap<u64, PwLink> = HashMap::new();
                        let reader = BufReader::new(stdout);
                        let deserializer = serde_json::Deserializer::from_reader(reader);

                        for batch in deserializer.into_iter::<Vec<Value>>() {
                            let Ok(items) = batch else {
                                break;
                            };
                            apply_batch(&mut nodes, &mut links, items);
                            let snap = compute_snapshot(&nodes, &links);
                            if snap != last_sent {
                                last_sent = snap.clone();
                                if futures::executor::block_on(tx.send(snap)).is_err() {
                                    let _ = child.kill();
                                    let _ = child.wait();
                                    return;
                                }
                            }
                        }

                        let _ = child.kill();
                        let _ = child.wait();
                        if last_sent.any_active() {
                            last_sent = PrivacySnapshot::default();
                            if futures::executor::block_on(tx.send(last_sent.clone())).is_err() {
                                return;
                            }
                        }
                        thread::sleep(Duration::from_secs(2));
                    }
                });

                while let Some(snap) = rx.next().await {
                    if output.send(snap).await.is_err() {
                        break;
                    }
                }
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_apple_m5_internal_dsp_and_detects_real_apps() {
        let mut nodes = HashMap::new();
        let mut links = HashMap::new();

        // Apple M5 internal mic DSP (must NEVER trigger mic dot, even if running!)
        let batch: Vec<Value> = serde_json::from_str(
            r#"[
                {"id": 73, "type": "PipeWire:Interface:Node", "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Stream/Input/Audio",
                        "node.name": "sgv2.mic.j704.in",
                        "node.group": "filter-chain-66173-8",
                        "node.virtual": true,
                        "node.passive": true
                    }
                }},
                {"id": 213, "type": "PipeWire:Interface:Node", "info": {
                    "state": "suspended",
                    "props": {
                        "media.class": "Video/Source",
                        "node.name": "aurora_camera_denoise.v4l2_input.platform-4a0000000.isp",
                        "node.description": "MacBook Pro Camera"
                    }
                }}
            ]"#,
        )
        .unwrap();
        apply_batch(&mut nodes, &mut links, batch);
        let idle = compute_snapshot(&nodes, &links);
        assert!(!idle.any_active(), "idle M5 must have zero false positives");

        // Now add real Firefox mic + Chrome camera + Kooha screen share
        let active_batch: Vec<Value> = serde_json::from_str(
            r#"[
                {"id": 300, "type": "PipeWire:Interface:Node", "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Stream/Input/Audio",
                        "node.name": "Firefox",
                        "application.name": "Firefox"
                    }
                }},
                {"id": 213, "type": "PipeWire:Interface:Node", "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Video/Source",
                        "node.name": "aurora_camera_denoise.v4l2_input.platform-4a0000000.isp",
                        "node.description": "MacBook Pro Camera"
                    }
                }},
                {"id": 301, "type": "PipeWire:Interface:Node", "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Stream/Input/Video",
                        "application.name": "Google Chrome"
                    }
                }},
                {"id": 401, "type": "PipeWire:Interface:Link", "info": {
                    "output-node-id": 213,
                    "input-node-id": 301,
                    "state": "active"
                }},
                {"id": 250, "type": "PipeWire:Interface:Node", "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Video/Source",
                        "node.name": "xdg-desktop-portal-cosmic"
                    }
                }},
                {"id": 302, "type": "PipeWire:Interface:Node", "info": {
                    "state": "running",
                    "props": {
                        "media.class": "Stream/Input/Video",
                        "application.name": "Kooha"
                    }
                }},
                {"id": 402, "type": "PipeWire:Interface:Link", "info": {
                    "output-node-id": 250,
                    "input-node-id": 302,
                    "state": "active"
                }}
            ]"#,
        )
        .unwrap();
        apply_batch(&mut nodes, &mut links, active_batch);
        let active = compute_snapshot(&nodes, &links);
        assert_eq!(active.mic_apps, vec!["Firefox"]);
        assert_eq!(active.camera_apps, vec!["Google Chrome"]);
        assert_eq!(active.screen_apps, vec!["Kooha"]);
    }
}
