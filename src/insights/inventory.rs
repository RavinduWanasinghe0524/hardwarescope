//! Hardware inventory snapshot extraction, deterministic hashing, and change diffing.
//!
//! Uses stable local IDs for CPU, RAM, GPUs, storage drives, and battery.
//! Serial numbers are retained strictly inside local `HardwareInventoryItem`
//! records and are excluded from timeline event summaries and default exports.

use std::collections::{BTreeMap, HashMap};

use uuid::Uuid;

use crate::models::{
    ComponentType, HardwareInventoryItem, HardwareSnapshot, InventoryChangeType, InventoryDiff,
    Severity, TimelineEvent,
};

const GIB: f64 = 1_073_741_824.0;

/// Extracts a normalized list of hardware inventory items from a live snapshot.
pub fn extract_inventory(snapshot: &HardwareSnapshot) -> Vec<HardwareInventoryItem> {
    let ts = snapshot.timestamp_ms;
    let mut items = Vec::new();

    // CPU
    let mut cpu_specs = BTreeMap::new();
    cpu_specs.insert(
        "cores".to_string(),
        format!(
            "{} physical / {} logical",
            snapshot.cpu.cores, snapshot.cpu.logical_processors
        ),
    );
    items.push(HardwareInventoryItem {
        id: "inv-cpu-0".to_string(),
        component: ComponentType::Cpu,
        name: snapshot.cpu.model.clone(),
        identifier: Some(format!(
            "cpu-{}c-{}t",
            snapshot.cpu.cores, snapshot.cpu.logical_processors
        )),
        serial_number: None,
        specs: cpu_specs,
        first_seen_ms: ts,
        last_seen_ms: ts,
    });

    // RAM
    let mut ram_specs = BTreeMap::new();
    let total_gib = snapshot.ram.total_bytes as f64 / GIB;
    ram_specs.insert("total_capacity".to_string(), format!("{total_gib:.1} GiB"));
    ram_specs.insert(
        "total_bytes".to_string(),
        snapshot.ram.total_bytes.to_string(),
    );
    if !snapshot.ram.modules.is_empty() {
        ram_specs.insert(
            "module_count".to_string(),
            snapshot.ram.modules.len().to_string(),
        );
        if let Some(speed) = snapshot.ram.modules.iter().find_map(|m| m.speed_mhz) {
            ram_specs.insert("speed".to_string(), format!("{speed} MHz"));
        }
        if let Some(mem_type) = snapshot
            .ram
            .modules
            .iter()
            .find_map(|m| m.memory_type.clone())
        {
            ram_specs.insert("type".to_string(), mem_type);
        }
    }
    items.push(HardwareInventoryItem {
        id: "inv-ram-0".to_string(),
        component: ComponentType::Ram,
        name: format!("System Memory ({total_gib:.1} GiB)"),
        identifier: Some("system-ram".to_string()),
        serial_number: None,
        specs: ram_specs,
        first_seen_ms: ts,
        last_seen_ms: ts,
    });

    // GPUs
    for gpu in &snapshot.gpus {
        let mut specs = BTreeMap::new();
        specs.insert("vendor".to_string(), gpu.vendor.clone());
        specs.insert(
            "type".to_string(),
            if gpu.is_integrated {
                "Integrated".to_string()
            } else {
                "Dedicated".to_string()
            },
        );
        if let Some(vram) = gpu.vram_total_mb.value {
            specs.insert("vram".to_string(), format!("{vram:.0} MB"));
        }
        items.push(HardwareInventoryItem {
            id: format!("inv-gpu-{}", gpu.id),
            component: ComponentType::Gpu,
            name: gpu.name.clone(),
            identifier: Some(gpu.id.clone()),
            serial_number: None,
            specs,
            first_seen_ms: ts,
            last_seen_ms: ts,
        });
    }

    // Storage Drives
    for drive in &snapshot.drives {
        let mut specs = BTreeMap::new();
        specs.insert("interface".to_string(), drive.interface_type.clone());
        specs.insert("media_type".to_string(), drive.media_type.clone());
        if let Some(bytes) = drive.capacity_bytes {
            let gb = bytes as f64 / 1_000_000_000.0;
            if gb >= 1000.0 {
                specs.insert("capacity".to_string(), format!("{:.2} TB", gb / 1000.0));
            } else {
                specs.insert("capacity".to_string(), format!("{gb:.0} GB"));
            }
        }
        items.push(HardwareInventoryItem {
            id: format!("inv-drive-{}", drive.id),
            component: ComponentType::Storage,
            name: drive.model.clone(),
            identifier: Some(drive.id.clone()),
            serial_number: drive.serial_number.clone(),
            specs,
            first_seen_ms: ts,
            last_seen_ms: ts,
        });
    }

    // Battery (only if present)
    if snapshot.battery.present {
        let mut specs = BTreeMap::new();
        if let Some(design) = snapshot.battery.design_capacity_mwh.value {
            specs.insert("design_capacity".to_string(), format!("{design:.0} mWh"));
        }
        if let Some(full) = snapshot.battery.full_charge_capacity_mwh.value {
            specs.insert("full_charge_capacity".to_string(), format!("{full:.0} mWh"));
        }
        items.push(HardwareInventoryItem {
            id: "inv-battery-0".to_string(),
            component: ComponentType::Battery,
            name: "System Battery".to_string(),
            identifier: Some("system-battery".to_string()),
            serial_number: None,
            specs,
            first_seen_ms: ts,
            last_seen_ms: ts,
        });
    }

    items.sort_by(|a, b| a.id.cmp(&b.id));
    items
}

/// Computes a stable FNV-1a 64-bit hash over canonical inventory attributes
/// (excluding timestamps so identical hardware produces an identical hash).
pub fn compute_inventory_hash(items: &[HardwareInventoryItem]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    let prime: u64 = 0x100000001b3;

    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= b as u64;
            hash = hash.wrapping_mul(prime);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(prime);
    };

    let mut sorted = items.to_vec();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));

    for item in &sorted {
        feed(item.id.as_bytes());
        feed(format!("{:?}", item.component).as_bytes());
        feed(item.name.as_bytes());
        for (k, v) in &item.specs {
            // Exclude volatile full_charge_capacity from structural inventory hash
            if k == "full_charge_capacity" {
                continue;
            }
            feed(k.as_bytes());
            feed(v.as_bytes());
        }
    }

    format!("{hash:016x}")
}

/// Preserves `first_seen_ms` timestamps from `previous` for items still present in `current`.
pub fn merge_first_seen(previous: &[HardwareInventoryItem], current: &mut [HardwareInventoryItem]) {
    let prev_map: HashMap<&str, i64> = previous
        .iter()
        .map(|item| (item.id.as_str(), item.first_seen_ms))
        .collect();
    for item in current.iter_mut() {
        if let Some(&first_seen) = prev_map.get(item.id.as_str()) {
            item.first_seen_ms = first_seen;
        }
    }
}

/// Compares `previous` and `current` hardware inventory snapshots and returns
/// structured `InventoryDiff` entries along with corresponding `TimelineEvent`
/// records. Never embeds raw serial numbers in summaries or event payloads.
pub fn diff_inventory(
    previous: &[HardwareInventoryItem],
    current: &[HardwareInventoryItem],
    timestamp_ms: i64,
) -> (Vec<InventoryDiff>, Vec<TimelineEvent>) {
    let prev_map: HashMap<&str, &HardwareInventoryItem> =
        previous.iter().map(|i| (i.id.as_str(), i)).collect();
    let curr_map: HashMap<&str, &HardwareInventoryItem> =
        current.iter().map(|i| (i.id.as_str(), i)).collect();

    let mut diffs = Vec::new();
    let mut events = Vec::new();

    // Detect Added or Changed components
    for (id, curr) in &curr_map {
        match prev_map.get(id) {
            None => {
                let curr_desc = describe_item(curr);
                let summary = format!(
                    "New {:?} component detected: {} ({}).",
                    curr.component, curr.name, curr_desc
                );
                let diff = InventoryDiff {
                    id: format!("diff-{}", Uuid::new_v4()),
                    timestamp_ms,
                    change_type: InventoryChangeType::Added,
                    component: curr.component,
                    item_name: curr.name.clone(),
                    previous_value: None,
                    current_value: Some(curr_desc.clone()),
                    summary: summary.clone(),
                };
                events.push(TimelineEvent {
                    id: format!("evt-{}", Uuid::new_v4()),
                    timestamp_ms,
                    event_type: "inventory_diff".to_string(),
                    severity: Severity::Info,
                    title: format!("{:?} added: {}", curr.component, curr.name),
                    details: summary,
                    component_id: Some(curr.id.clone()),
                    evidence: vec![
                        format!("Change: Added"),
                        format!("Component: {:?}", curr.component),
                        format!("Specs: {}", curr_desc),
                    ],
                });
                diffs.push(diff);
            }
            Some(prev) => {
                if let Some((prev_val, curr_val, field_desc)) = detect_structural_change(prev, curr)
                {
                    let summary = format!(
                        "{:?} {} changed ({}): {} -> {}.",
                        curr.component, curr.name, field_desc, prev_val, curr_val
                    );
                    let diff = InventoryDiff {
                        id: format!("diff-{}", Uuid::new_v4()),
                        timestamp_ms,
                        change_type: InventoryChangeType::Changed,
                        component: curr.component,
                        item_name: curr.name.clone(),
                        previous_value: Some(prev_val.clone()),
                        current_value: Some(curr_val.clone()),
                        summary: summary.clone(),
                    };
                    events.push(TimelineEvent {
                        id: format!("evt-{}", Uuid::new_v4()),
                        timestamp_ms,
                        event_type: "inventory_diff".to_string(),
                        severity: Severity::Attention,
                        title: format!("{:?} changed: {}", curr.component, curr.name),
                        details: summary,
                        component_id: Some(curr.id.clone()),
                        evidence: vec![
                            format!("Field: {}", field_desc),
                            format!("Previous: {}", prev_val),
                            format!("Current: {}", curr_val),
                        ],
                    });
                    diffs.push(diff);
                }
            }
        }
    }

    // Detect Removed components
    for (id, prev) in &prev_map {
        if !curr_map.contains_key(id) {
            let prev_desc = describe_item(prev);
            let summary = format!(
                "{:?} component no longer present: {} ({}).",
                prev.component, prev.name, prev_desc
            );
            let diff = InventoryDiff {
                id: format!("diff-{}", Uuid::new_v4()),
                timestamp_ms,
                change_type: InventoryChangeType::Removed,
                component: prev.component,
                item_name: prev.name.clone(),
                previous_value: Some(prev_desc.clone()),
                current_value: None,
                summary: summary.clone(),
            };
            events.push(TimelineEvent {
                id: format!("evt-{}", Uuid::new_v4()),
                timestamp_ms,
                event_type: "inventory_diff".to_string(),
                severity: Severity::Attention,
                title: format!("{:?} removed: {}", prev.component, prev.name),
                details: summary,
                component_id: Some(prev.id.clone()),
                evidence: vec![
                    "Change: Removed".to_string(),
                    format!("Component: {:?}", prev.component),
                    format!("Previous specs: {}", prev_desc),
                ],
            });
            diffs.push(diff);
        }
    }

    diffs.sort_by(|a, b| a.item_name.cmp(&b.item_name));
    (diffs, events)
}

fn detect_structural_change(
    prev: &HardwareInventoryItem,
    curr: &HardwareInventoryItem,
) -> Option<(String, String, &'static str)> {
    // RAM capacity change
    if curr.component == ComponentType::Ram {
        let prev_cap = prev.specs.get("total_capacity");
        let curr_cap = curr.specs.get("total_capacity");
        if prev_cap != curr_cap {
            return Some((
                prev_cap.cloned().unwrap_or_else(|| "Unknown".to_string()),
                curr_cap.cloned().unwrap_or_else(|| "Unknown".to_string()),
                "capacity",
            ));
        }
        return None;
    }

    // Name / model change (e.g., CPU upgraded or GPU replaced in same slot)
    if prev.name != curr.name {
        return Some((prev.name.clone(), curr.name.clone(), "model"));
    }

    // Key hardware spec changes
    for (key, label) in [
        ("capacity", "capacity"),
        ("vram", "VRAM"),
        ("design_capacity", "design capacity"),
        ("cores", "core configuration"),
    ] {
        if prev.specs.get(key) != curr.specs.get(key) {
            return Some((
                prev.specs
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| "Unknown".to_string()),
                curr.specs
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| "Unknown".to_string()),
                label,
            ));
        }
    }

    None
}

fn describe_item(item: &HardwareInventoryItem) -> String {
    if item.specs.is_empty() {
        return item.name.clone();
    }
    item.specs
        .iter()
        .filter(|(k, _)| k.as_str() != "total_bytes")
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_item(
        id: &str,
        component: ComponentType,
        name: &str,
        specs: &[(&str, &str)],
        serial: Option<&str>,
    ) -> HardwareInventoryItem {
        let mut map = BTreeMap::new();
        for (k, v) in specs {
            map.insert((*k).to_string(), (*v).to_string());
        }
        HardwareInventoryItem {
            id: id.to_string(),
            component,
            name: name.to_string(),
            identifier: Some(id.to_string()),
            serial_number: serial.map(|s| s.to_string()),
            specs: map,
            first_seen_ms: 1_000,
            last_seen_ms: 1_000,
        }
    }

    #[test]
    fn detects_added_drive_removed_gpu_and_ram_upgrade() {
        let prev = vec![
            mk_item(
                "inv-ram-0",
                ComponentType::Ram,
                "System Memory (16.0 GiB)",
                &[("total_capacity", "16.0 GiB")],
                None,
            ),
            mk_item(
                "inv-gpu-0",
                ComponentType::Gpu,
                "RTX 4060",
                &[("vram", "8192 MB")],
                None,
            ),
        ];

        let curr = vec![
            mk_item(
                "inv-ram-0",
                ComponentType::Ram,
                "System Memory (32.0 GiB)",
                &[("total_capacity", "32.0 GiB")],
                None,
            ),
            mk_item(
                "inv-drive-1",
                ComponentType::Storage,
                "Crucial MX500",
                &[("capacity", "2.00 TB"), ("interface", "SATA")],
                Some("SECRET-SERIAL-XYZ"),
            ),
        ];

        let (diffs, events) = diff_inventory(&prev, &curr, 2_000);
        assert_eq!(diffs.len(), 3);
        assert_eq!(events.len(), 3);

        assert!(diffs.iter().any(|d| {
            d.change_type == InventoryChangeType::Changed
                && d.component == ComponentType::Ram
                && d.previous_value.as_deref() == Some("16.0 GiB")
                && d.current_value.as_deref() == Some("32.0 GiB")
        }));
        assert!(diffs.iter().any(|d| {
            d.change_type == InventoryChangeType::Added && d.component == ComponentType::Storage
        }));
        assert!(diffs.iter().any(|d| {
            d.change_type == InventoryChangeType::Removed && d.component == ComponentType::Gpu
        }));

        // Ensure raw serial number is never embedded in diff summaries or timeline events
        for d in &diffs {
            assert!(!d.summary.contains("SECRET-SERIAL-XYZ"));
        }
        for e in &events {
            assert!(!e.title.contains("SECRET-SERIAL-XYZ"));
            assert!(!e.details.contains("SECRET-SERIAL-XYZ"));
        }
    }

    #[test]
    fn identical_hardware_produces_stable_hash_and_zero_diffs() {
        let items = vec![mk_item(
            "inv-cpu-0",
            ComponentType::Cpu,
            "Ryzen 7",
            &[("cores", "8 physical / 16 logical")],
            None,
        )];
        let h1 = compute_inventory_hash(&items);
        let h2 = compute_inventory_hash(&items);
        assert_eq!(h1, h2);

        let (diffs, events) = diff_inventory(&items, &items, 5_000);
        assert!(diffs.is_empty());
        assert!(events.is_empty());
    }
}
