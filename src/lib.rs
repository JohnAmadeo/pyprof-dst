//! # PyProf - High-Performance System Profiling Library
//!
//! A Rust port of the Python pyprof library for profiling CPU, memory, and GPU metrics.
//! This library provides real-time monitoring capabilities for system resources.
//!
//! ## Architecture Decision: sysinfo crate
//!
//! After evaluating multiple options for system metrics collection:
//! - **sysinfo**: Cross-platform, high-level API, similar to Python's psutil
//! - **procfs**: Linux-specific, lower-level, potentially better performance
//! - **Hybrid approach**: Complex, premature optimization
//!
//! We chose **sysinfo** because:
//! 1. Cross-platform compatibility (Linux, macOS, Windows)
//! 2. API closely matches psutil's abstraction level
//! 3. Well-maintained with strong ecosystem support
//! 4. Provides both per-process and system-wide metrics
//! 5. Easier to maintain and extend for future GPU profiling
//!
//! Performance is still excellent while maintaining portability.

use sysinfo::{Pid, PidExt, ProcessExt, System, SystemExt};
use std::error::Error;
use std::fmt;

/// Error types for profiling operations
#[derive(Debug, Clone)]
pub enum ProfileError {
    /// Process not found or inaccessible
    ProcessNotFound(u32),
    /// System metrics unavailable
    SystemMetricsUnavailable,
    /// Invalid measurement
    InvalidMeasurement(String),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ProfileError::ProcessNotFound(pid) => write!(f, "Process with PID {} not found", pid),
            ProfileError::SystemMetricsUnavailable => write!(f, "System metrics unavailable"),
            ProfileError::InvalidMeasurement(msg) => write!(f, "Invalid measurement: {}", msg),
        }
    }
}

impl Error for ProfileError {}

/// CPU profiling functionality
///
/// Mirrors the Python ProfileCPU class, providing per-process CPU utilization.
pub struct ProfileCpu {
    pid: u32,
    cpu_count: usize,
    system: System,
}

impl ProfileCpu {
    /// Create a new CPU profiler for the given process ID
    ///
    /// # Arguments
    /// * `pid` - Process ID to monitor
    ///
    /// # Returns
    /// Result containing ProfileCpu or ProfileError
    pub fn new(pid: u32) -> Result<Self, ProfileError> {
        let mut system = System::new_all();
        system.refresh_all();

        // Verify process exists
        let pid_obj = Pid::from_u32(pid);
        if system.process(pid_obj).is_none() {
            return Err(ProfileError::ProcessNotFound(pid));
        }

        let cpu_count = system.cpus().len();
        if cpu_count == 0 {
            return Err(ProfileError::SystemMetricsUnavailable);
        }

        // Initial measurement (Python code does cpu_percent() in __init__)
        std::thread::sleep(std::time::Duration::from_millis(100));

        Ok(ProfileCpu {
            pid,
            cpu_count,
            system,
        })
    }

    /// Get current CPU usage percentage
    ///
    /// Returns CPU usage normalized by CPU count, matching Python behavior:
    /// `return self.cpu_handler.cpu_percent() / self.__cpu_count`
    pub fn get_usage(&mut self) -> Result<f32, ProfileError> {
        let pid_obj = Pid::from_u32(self.pid);

        // Refresh process information
        self.system.refresh_process(pid_obj);

        if let Some(process) = self.system.process(pid_obj) {
            // cpu_usage() returns percentage across all CPUs
            // Normalize by CPU count to match Python behavior
            let cpu_usage = process.cpu_usage() / self.cpu_count as f32;
            Ok(cpu_usage)
        } else {
            Err(ProfileError::ProcessNotFound(self.pid))
        }
    }

    /// Get the number of logical CPUs
    pub fn cpu_count(&self) -> usize {
        self.cpu_count
    }
}

/// Memory profiling functionality
///
/// Mirrors the Python ProfileRAM class, providing per-process memory usage.
pub struct ProfileMemory {
    pid: u32,
    system: System,
}

impl ProfileMemory {
    /// Create a new memory profiler for the given process ID
    ///
    /// # Arguments
    /// * `pid` - Process ID to monitor
    ///
    /// # Returns
    /// Result containing ProfileMemory or ProfileError
    pub fn new(pid: u32) -> Result<Self, ProfileError> {
        let mut system = System::new_all();
        system.refresh_all();

        // Verify process exists
        let pid_obj = Pid::from_u32(pid);
        if system.process(pid_obj).is_none() {
            return Err(ProfileError::ProcessNotFound(pid));
        }

        Ok(ProfileMemory {
            pid,
            system,
        })
    }

    /// Get current memory usage in megabytes (MB)
    ///
    /// Returns RSS (Resident Set Size) in MB, matching Python behavior:
    /// `return self.ram_handler.memory_info().rss / 1024**2`
    pub fn get_usage(&mut self) -> Result<f64, ProfileError> {
        let pid_obj = Pid::from_u32(self.pid);

        // Refresh process information
        self.system.refresh_process(pid_obj);

        if let Some(process) = self.system.process(pid_obj) {
            // memory() returns bytes, convert to MB
            let memory_bytes = process.memory();
            let memory_mb = memory_bytes as f64 / (1024.0 * 1024.0);
            Ok(memory_mb)
        } else {
            Err(ProfileError::ProcessNotFound(self.pid))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process;

    #[test]
    fn test_cpu_profiler_creation() {
        let current_pid = process::id();
        let profiler = ProfileCpu::new(current_pid);
        assert!(profiler.is_ok(), "Should create CPU profiler for current process");
    }

    #[test]
    fn test_cpu_profiler_invalid_pid() {
        // Use an invalid PID (very high number unlikely to exist)
        let profiler = ProfileCpu::new(999999);
        assert!(profiler.is_err(), "Should fail for invalid PID");
    }

    #[test]
    fn test_cpu_usage_retrieval() {
        let current_pid = process::id();
        let mut profiler = ProfileCpu::new(current_pid).expect("Failed to create profiler");

        // Get usage multiple times to ensure it works
        for _ in 0..3 {
            let usage = profiler.get_usage();
            assert!(usage.is_ok(), "Should successfully retrieve CPU usage");

            let usage_value = usage.unwrap();
            assert!(usage_value >= 0.0, "CPU usage should be non-negative");
            // CPU usage can exceed 100% in the raw value, but normalized should be reasonable
            println!("CPU usage: {}%", usage_value);

            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    #[test]
    fn test_memory_profiler_creation() {
        let current_pid = process::id();
        let profiler = ProfileMemory::new(current_pid);
        assert!(profiler.is_ok(), "Should create memory profiler for current process");
    }

    #[test]
    fn test_memory_profiler_invalid_pid() {
        let profiler = ProfileMemory::new(999999);
        assert!(profiler.is_err(), "Should fail for invalid PID");
    }

    #[test]
    fn test_memory_usage_retrieval() {
        let current_pid = process::id();
        let mut profiler = ProfileMemory::new(current_pid).expect("Failed to create profiler");

        // Get usage multiple times to ensure it works
        for _ in 0..3 {
            let usage = profiler.get_usage();
            assert!(usage.is_ok(), "Should successfully retrieve memory usage");

            let usage_mb = usage.unwrap();
            assert!(usage_mb > 0.0, "Memory usage should be positive");
            println!("Memory usage: {} MB", usage_mb);

            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    #[test]
    fn test_cpu_count() {
        let current_pid = process::id();
        let profiler = ProfileCpu::new(current_pid).expect("Failed to create profiler");

        let cpu_count = profiler.cpu_count();
        assert!(cpu_count > 0, "CPU count should be positive");
        println!("CPU count: {}", cpu_count);
    }

    #[test]
    fn test_combined_profiling() {
        let current_pid = process::id();

        let mut cpu_profiler = ProfileCpu::new(current_pid).expect("Failed to create CPU profiler");
        let mut mem_profiler = ProfileMemory::new(current_pid).expect("Failed to create memory profiler");

        // Simulate some work
        let mut _data = Vec::new();
        for i in 0..1000 {
            _data.push(i);
        }

        let cpu_usage = cpu_profiler.get_usage().expect("Failed to get CPU usage");
        let mem_usage = mem_profiler.get_usage().expect("Failed to get memory usage");

        println!("Combined profiling - CPU: {}%, Memory: {} MB", cpu_usage, mem_usage);

        assert!(cpu_usage >= 0.0);
        assert!(mem_usage > 0.0);
    }
}
