use anyhow::Result;
use traffic_common::{InterfaceCounters, TrafficScope};

#[cfg(windows)]
mod native {
    use super::*;
    use windows::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
    };
    use windows::Win32::NetworkManagement::Ndis::IF_OPER_STATUS;

    const IF_TYPE_ETHERNET_CSMACD: u32 = 6;
    const IF_TYPE_IEEE80211: u32 = 71;
    const IF_OPER_STATUS_UP: i32 = 1;
    const HARDWARE_INTERFACE_FLAG: u8 = 1 << 0;
    const FILTER_INTERFACE_FLAG: u8 = 1 << 1;

    fn wide_string(value: &[u16]) -> String {
        let length = value.iter().position(|c| *c == 0).unwrap_or(value.len());
        String::from_utf16_lossy(&value[..length])
    }

    fn scope(row: &MIB_IF_ROW2) -> TrafficScope {
        match (
            row.Type,
            row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE_FLAG != 0,
        ) {
            (IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211, true) => TrafficScope::PhysicalInterface,
            _ => TrafficScope::VirtualInterface,
        }
    }

    unsafe fn collect_table(table: *const MIB_IF_TABLE2) -> Vec<InterfaceCounters> {
        let table = &*table;
        let rows = std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);
        rows.iter()
            .filter(|row| row.InterfaceAndOperStatusFlags._bitfield & FILTER_INTERFACE_FLAG == 0)
            .map(|row| InterfaceCounters {
                interface_id: format!("luid:{}", row.InterfaceLuid.Value),
                name: wide_string(&row.Alias),
                scope: scope(row),
                is_up: row.OperStatus == IF_OPER_STATUS(IF_OPER_STATUS_UP),
                rx_bytes: row.InOctets,
                tx_bytes: row.OutOctets,
            })
            .collect()
    }

    pub fn snapshot() -> Result<Vec<InterfaceCounters>> {
        let mut table = std::ptr::null_mut();
        unsafe {
            GetIfTable2(&mut table).ok()?;
            let result = collect_table(table);
            FreeMibTable(table as _);
            Ok(result)
        }
    }
}

#[cfg(windows)]
pub use native::snapshot;

#[cfg(not(windows))]
pub fn snapshot() -> Result<Vec<InterfaceCounters>> {
    anyhow::bail!("traffic-windows can only collect Windows interfaces on a Windows host")
}
