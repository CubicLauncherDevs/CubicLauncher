use sysinfo::{MemoryRefreshKind, RefreshKind, System};

#[derive(Debug, Clone, Copy)]
pub struct RecommendedRam {
    pub total_gb: u32,
    pub min_gb: u32,
    pub max_gb: u32,
}

fn calculate_recommended_gb(total_gb: u32) -> u32 {
    if total_gb <= 4 {
        2
    } else if total_gb <= 8 {
        (((total_gb as f64 / 3.0 * 2.0).round() / 2.0).clamp(2.0, 3.0)) as u32
    } else {
        (((total_gb as f64 / 4.0 * 2.0).round() / 2.0).clamp(3.0, 8.0)) as u32
    }
}

pub fn process_memory_mb() -> u64 {
    let system = System::new_all();
    system
        .process(sysinfo::Pid::from_u32(std::process::id()))
        .map(|process| process.memory() / 1024 / 1024)
        .unwrap_or(0)
}

pub fn recommended_ram() -> RecommendedRam {
    let system = System::new_with_specifics(
        RefreshKind::new().with_memory(MemoryRefreshKind::new().with_ram()),
    );
    let total_gb = (system.total_memory() / 1024 / 1024 / 1024).max(1) as u32;
    let max_gb = calculate_recommended_gb(total_gb);
    let min_gb = (max_gb / 2).max(1);
    RecommendedRam {
        total_gb,
        min_gb,
        max_gb,
    }
}
