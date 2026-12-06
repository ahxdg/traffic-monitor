use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TrafficScope {
    PhysicalInterface,
    VirtualInterface,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterfaceCounters {
    pub interface_id: String,
    pub name: String,
    pub scope: TrafficScope,
    pub is_up: bool,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}
