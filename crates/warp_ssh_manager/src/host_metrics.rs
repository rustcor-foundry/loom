pub const REMOTE_METRICS_PROBE_MARKER: &str = "__loom_metrics_v1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RemoteMetricSource {
    SshTarget,
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteHostMetrics {
    pub source: RemoteMetricSource,
    pub cpu_load_1m: Option<String>,
    pub memory_used_kib: Option<u64>,
    pub memory_total_kib: Option<u64>,
    pub disk_used_kib: Option<u64>,
    pub disk_total_kib: Option<u64>,
}

pub fn build_remote_metrics_probe_command() -> &'static str {
    "cpu_load=$(awk '{print $1}' /proc/loadavg 2>/dev/null); mem_total=$(awk '/MemTotal:/ {print $2}' /proc/meminfo 2>/dev/null); mem_avail=$(awk '/MemAvailable:/ {print $2}' /proc/meminfo 2>/dev/null); if [ -n \"$mem_total\" ] && [ -n \"$mem_avail\" ]; then mem_used=$((mem_total-mem_avail)); else mem_used=unknown; fi; disk_total=$(df -Pk / 2>/dev/null | awk 'NR==2 {print $2}'); disk_used=$(df -Pk / 2>/dev/null | awk 'NR==2 {print $3}'); printf '__loom_metrics_v1 source=ssh-target cpu_load_1m=%s memory_used_kib=%s memory_total_kib=%s disk_used_kib=%s disk_total_kib=%s\\n' \"${cpu_load:-unknown}\" \"${mem_used:-unknown}\" \"${mem_total:-unknown}\" \"${disk_used:-unknown}\" \"${disk_total:-unknown}\""
}

pub fn parse_remote_metrics_probe_output(output: &str) -> Option<RemoteHostMetrics> {
    output
        .lines()
        .filter_map(parse_remote_metrics_probe_line)
        .next_back()
}

fn parse_remote_metrics_probe_line(line: &str) -> Option<RemoteHostMetrics> {
    let marker_index = line
        .split_whitespace()
        .position(|token| token == REMOTE_METRICS_PROBE_MARKER)?;
    let mut source = RemoteMetricSource::Unknown;
    let mut cpu_load_1m = None;
    let mut memory_used_kib = None;
    let mut memory_total_kib = None;
    let mut disk_used_kib = None;
    let mut disk_total_kib = None;

    for token in line.split_whitespace().skip(marker_index + 1) {
        let Some((key, value)) = token.split_once('=') else {
            continue;
        };
        match key {
            "source" => {
                source = match value {
                    "ssh-target" => RemoteMetricSource::SshTarget,
                    _ => RemoteMetricSource::Unknown,
                };
            }
            "cpu_load_1m" => cpu_load_1m = parse_metric_string(value),
            "memory_used_kib" => memory_used_kib = parse_metric_u64(value),
            "memory_total_kib" => memory_total_kib = parse_metric_u64(value),
            "disk_used_kib" => disk_used_kib = parse_metric_u64(value),
            "disk_total_kib" => disk_total_kib = parse_metric_u64(value),
            _ => {}
        }
    }

    Some(RemoteHostMetrics {
        source,
        cpu_load_1m,
        memory_used_kib,
        memory_total_kib,
        disk_used_kib,
        disk_total_kib,
    })
}

fn parse_metric_string(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value == "unknown" {
        return None;
    }
    Some(value.to_string())
}

fn parse_metric_u64(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.is_empty() || value == "unknown" {
        return None;
    }
    value.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_remote_metrics_probe_line() {
        let metrics = parse_remote_metrics_probe_output(
            "__loom_metrics_v1 source=ssh-target cpu_load_1m=0.42 memory_used_kib=1024 memory_total_kib=2048 disk_used_kib=4096 disk_total_kib=8192",
        )
        .unwrap();

        assert_eq!(metrics.source, RemoteMetricSource::SshTarget);
        assert_eq!(metrics.cpu_load_1m.as_deref(), Some("0.42"));
        assert_eq!(metrics.memory_used_kib, Some(1024));
        assert_eq!(metrics.memory_total_kib, Some(2048));
        assert_eq!(metrics.disk_used_kib, Some(4096));
        assert_eq!(metrics.disk_total_kib, Some(8192));
    }

    #[test]
    fn parser_uses_latest_metrics_line_and_tolerates_unknowns() {
        let metrics = parse_remote_metrics_probe_output(
            "noise\n__loom_metrics_v1 source=ssh-target cpu_load_1m=0.10 memory_used_kib=1 memory_total_kib=2 disk_used_kib=3 disk_total_kib=4\n__loom_metrics_v1 source=ssh-target cpu_load_1m=unknown memory_used_kib=unknown memory_total_kib=8 disk_used_kib=unknown disk_total_kib=16",
        )
        .unwrap();

        assert_eq!(metrics.cpu_load_1m, None);
        assert_eq!(metrics.memory_used_kib, None);
        assert_eq!(metrics.memory_total_kib, Some(8));
        assert_eq!(metrics.disk_used_kib, None);
        assert_eq!(metrics.disk_total_kib, Some(16));
    }

    #[test]
    fn probe_command_emits_the_metrics_marker() {
        assert!(build_remote_metrics_probe_command().contains(REMOTE_METRICS_PROBE_MARKER));
    }
}
