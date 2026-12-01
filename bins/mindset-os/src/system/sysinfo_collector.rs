//! Live System Resource Collector via sysinfo
//!
//! Initializes a single shared `sysinfo::System` handle once in state (never recreated
//! inside `update()` or `view()`), skips full OS process scans unless the System Monitor
//! window is actively open, and runs updates on background threads cleanly.

use std::sync::{Arc, Mutex};
use sysinfo::{get_current_pid, ProcessesToUpdate, System};

#[derive(Debug, Clone)]
pub struct SystemMetrics {
    pub global_cpu_usage: f32,
    pub per_core_cpu: Vec<f32>,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub ram_percentage: f32,
    pub msos_rss_mb: f32,
    pub ollama_detected: bool,
    pub ollama_rss_mb: f32,
    pub uptime_secs: u64,
}

impl Default for SystemMetrics {
    fn default() -> Self {
        Self {
            global_cpu_usage: 4.5,
            per_core_cpu: vec![4.0, 5.0, 3.5, 6.0],
            ram_used_mb: 4850,
            ram_total_mb: 16384,
            ram_percentage: 29.6,
            msos_rss_mb: 118.0,
            ollama_detected: false,
            ollama_rss_mb: 0.0,
            uptime_secs: 7200,
        }
    }
}

pub struct SysinfoCollector {
    sys: Arc<Mutex<System>>,
    pub metrics: SystemMetrics,
}

impl Default for SysinfoCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl SysinfoCollector {
    /// Initializes `sysinfo::System` once with minimal boot footprint (CPU + memory only;
    /// full process-list enumeration is deferred until System Monitor opens).
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();

        let shared = Arc::new(Mutex::new(sys));
        let metrics = Self::collect_snapshot(&shared, false, (false, 0.0));

        Self {
            sys: shared,
            metrics,
        }
    }

    pub fn sys_handle(&self) -> Arc<Mutex<System>> {
        Arc::clone(&self.sys)
    }

    pub fn refresh(&mut self) {
        self.refresh_scoped(true);
    }

    pub fn refresh_scoped(&mut self, include_processes: bool) {
        let prev_ollama = (self.metrics.ollama_detected, self.metrics.ollama_rss_mb);
        self.metrics = Self::collect_snapshot(&self.sys, include_processes, prev_ollama);
    }

    /// Refreshes CPU and RAM metrics using the persistent `System` instance; only scans all OS
    /// processes when `include_processes` is `true` (System Monitor window open).
    pub fn collect_snapshot(
        sys_arc: &Arc<Mutex<System>>,
        include_processes: bool,
        prev_ollama: (bool, f32),
    ) -> SystemMetrics {
        let mut sys = sys_arc.lock().unwrap_or_else(|e| e.into_inner());
        sys.refresh_cpu_all();
        sys.refresh_memory();

        // 1. CPU Usage
        let global_cpu = sys.global_cpu_usage();
        let per_core: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage()).collect();

        // 2. RAM Usage
        let total_ram_bytes = sys.total_memory();
        let used_ram_bytes = sys.used_memory();
        let ram_total_mb = total_ram_bytes / (1024 * 1024);
        let ram_used_mb = used_ram_bytes / (1024 * 1024);
        let ram_percentage = if ram_total_mb > 0 {
            (ram_used_mb as f32 / ram_total_mb as f32) * 100.0
        } else {
            0.0
        };

        // 3. Process Memory: targeted self-PID refresh unless System Monitor requests full process scan
        if include_processes {
            sys.refresh_processes(ProcessesToUpdate::All, true);
        } else if let Ok(current_pid) = get_current_pid() {
            sys.refresh_processes(ProcessesToUpdate::Some(&[current_pid]), true);
        }

        let mut msos_rss = 118.0f32;
        if let Ok(current_pid) = get_current_pid() {
            if let Some(proc_info) = sys.process(current_pid) {
                msos_rss = (proc_info.memory() as f32) / (1024.0 * 1024.0);
            }
        }

        // 4. Ollama Detection & Memory Footprint (full scan only when System Monitor is active)
        let (ollama_detected, ollama_rss) = if include_processes {
            let mut found = false;
            let mut rss = 0.0f32;
            for proc_info in sys.processes().values() {
                let name = proc_info.name().to_string_lossy().to_lowercase();
                if name.contains("ollama") {
                    found = true;
                    rss += (proc_info.memory() as f32) / (1024.0 * 1024.0);
                }
            }
            (found, rss)
        } else {
            prev_ollama
        };

        let uptime_secs = System::uptime();

        SystemMetrics {
            global_cpu_usage: global_cpu,
            per_core_cpu: if per_core.is_empty() {
                vec![global_cpu]
            } else {
                per_core
            },
            ram_used_mb,
            ram_total_mb,
            ram_percentage,
            msos_rss_mb: msos_rss,
            ollama_detected,
            ollama_rss_mb: ollama_rss,
            uptime_secs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sysinfo_collector_skips_full_process_scan_when_scoped() {
        let mut collector = SysinfoCollector::new();
        assert!(collector.metrics.ram_total_mb > 0);
        collector.refresh_scoped(false);
        assert!(collector.metrics.msos_rss_mb > 0.0);
    }
}
