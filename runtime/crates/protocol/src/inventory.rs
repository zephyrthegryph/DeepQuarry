//! Machine-readable outer interactive selector inventory for BYOND 516.1687.
//!
//! This deliberately excludes the separate queue-message switch at
//! `byondcore.dll` VA `0x102ab63f`: its byte selectors are internal dispatch
//! classes, not outer packet identifiers.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    ClientToServer,
    ServerToClient,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrammarCoverage {
    Typed,
    BoundedOpaque,
    TransportEnvelope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectorInventoryEntry {
    pub direction: Direction,
    pub selector: u16,
    pub name: &'static str,
    pub coverage: GrammarCoverage,
}

macro_rules! entry {
    ($direction:ident, $selector:expr, $name:literal, $coverage:ident) => {
        SelectorInventoryEntry {
            direction: Direction::$direction,
            selector: $selector,
            name: $name,
            coverage: GrammarCoverage::$coverage,
        }
    };
}

/// Outer selectors established by the pinned switches plus retained target
/// captures. Entries are sorted by direction and numeric selector.
pub const OUTER_SELECTOR_INVENTORY_516_1687: &[SelectorInventoryEntry] = &[
    entry!(ClientToServer, 0x0000, "quit", Typed),
    entry!(ClientToServer, 0x0001, "interactive handshake", Typed),
    entry!(ClientToServer, 0x0002, "command event", Typed),
    entry!(ClientToServer, 0x000b, "view ready", Typed),
    entry!(
        ClientToServer,
        0x000c,
        "active client control",
        BoundedOpaque
    ),
    entry!(ClientToServer, 0x000d, "input state", Typed),
    entry!(
        ClientToServer,
        0x0019,
        "initialization acknowledgement",
        Typed
    ),
    entry!(ClientToServer, 0x001a, "phase one", Typed),
    entry!(ClientToServer, 0x003c, "resource selection", Typed),
    entry!(ClientToServer, 0x0062, "prompt reply", Typed),
    entry!(ClientToServer, 0x006b, "stat panel selection", Typed),
    entry!(
        ClientToServer,
        0x0073,
        "active client status",
        BoundedOpaque
    ),
    entry!(
        ClientToServer,
        0x0077,
        "initialization client control",
        BoundedOpaque
    ),
    entry!(ClientToServer, 0x0081, "browser topic", Typed),
    entry!(ClientToServer, 0x0092, "alert reply", Typed),
    entry!(ClientToServer, 0x009f, "resource request", Typed),
    entry!(ClientToServer, 0x00b7, "phase two acknowledgement", Typed),
    entry!(ServerToClient, 0x0000, "disconnect", Typed),
    entry!(ServerToClient, 0x0001, "interactive handshake", Typed),
    entry!(ServerToClient, 0x0007, "map update", Typed),
    entry!(ServerToClient, 0x0008, "atom lifecycle", Typed),
    entry!(ServerToClient, 0x0009, "appearance assignment", Typed),
    entry!(ServerToClient, 0x000e, "cache list", Typed),
    entry!(ServerToClient, 0x0011, "registered verb", Typed),
    entry!(ServerToClient, 0x0018, "initialization complete", Typed),
    entry!(ServerToClient, 0x0020, "area stream", Typed),
    entry!(ServerToClient, 0x0026, "appearance description", Typed),
    entry!(ServerToClient, 0x0027, "incoming text", Typed),
    entry!(ServerToClient, 0x0033, "client image add", Typed),
    entry!(ServerToClient, 0x0034, "client image remove", Typed),
    entry!(ServerToClient, 0x0037, "tick interval", Typed),
    entry!(ServerToClient, 0x0038, "view center", Typed),
    entry!(ServerToClient, 0x003b, "phase two", Typed),
    entry!(ServerToClient, 0x003e, "view layout", Typed),
    entry!(ServerToClient, 0x0061, "turf stream", Typed),
    entry!(ServerToClient, 0x0062, "prompt request", Typed),
    entry!(ServerToClient, 0x006a, "viewport/stat update", Typed),
    entry!(ServerToClient, 0x006d, "sound", Typed),
    entry!(ServerToClient, 0x0071, "client mob reference", Typed),
    entry!(ServerToClient, 0x0072, "server information", Typed),
    entry!(ServerToClient, 0x0076, "screen membership", Typed),
    entry!(ServerToClient, 0x0084, "browser content", Typed),
    entry!(ServerToClient, 0x008d, "initialization control A", Typed),
    entry!(ServerToClient, 0x0092, "alert request", Typed),
    entry!(ServerToClient, 0x009f, "resource exchange", Typed),
    entry!(
        ServerToClient,
        0x00a0,
        "extended transport",
        TransportEnvelope
    ),
    entry!(ServerToClient, 0x00a7, "targeted output", Typed),
    entry!(ServerToClient, 0x00a8, "winset", Typed),
    entry!(ServerToClient, 0x00af, "interface definition", Typed),
    entry!(ServerToClient, 0x00c8, "icon dimensions", Typed),
    entry!(ServerToClient, 0x00cd, "initialization control B", Typed),
    entry!(ServerToClient, 0x00ef, "phase three", Typed),
    entry!(ServerToClient, 0x00f0, "animation", Typed),
    entry!(ServerToClient, 0x00fe, "resource name", Typed),
];

/// Selectors in the pinned server's later queue-message switch. Exposing this
/// separately prevents them from drifting into [`crate::packet::ClientPacket`].
pub const INTERNAL_QUEUE_SELECTORS_516_1687: &[u8] = &[
    0x00, 0x2b, 0x42, 0x43, 0x4b, 0x52, 0x53, 0x58, 0x5f, 0x7b, 0x88, 0x94, 0x95, 0xa2, 0xa4, 0xbf,
    0xc0, 0xd9, 0xdb, 0xec,
];

pub fn selector(direction: Direction, value: u16) -> Option<&'static SelectorInventoryEntry> {
    OUTER_SELECTOR_INVENTORY_516_1687
        .iter()
        .find(|entry| entry.direction == direction && entry.selector == value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_is_unique_sorted_and_does_not_promote_queue_classes() {
        for pair in OUTER_SELECTOR_INVENTORY_516_1687.windows(2) {
            assert!(
                (pair[0].direction as u8, pair[0].selector)
                    < (pair[1].direction as u8, pair[1].selector)
            );
        }
        for value in INTERNAL_QUEUE_SELECTORS_516_1687 {
            if !matches!(value, 0x00) {
                assert!(selector(Direction::ClientToServer, u16::from(*value)).is_none());
            }
        }
    }

    #[test]
    fn every_production_dispatch_selector_is_in_the_inventory() {
        for value in [
            0x0000, 0x0002, 0x000b, 0x000d, 0x0019, 0x001a, 0x003c, 0x0062, 0x006b, 0x0081, 0x0092,
            0x009f, 0x00b7,
        ] {
            assert!(selector(Direction::ClientToServer, value).is_some());
        }
        for value in [
            0x0000, 0x0007, 0x0008, 0x0009, 0x000e, 0x0011, 0x0018, 0x0020, 0x0026, 0x0027, 0x0033,
            0x0034, 0x0037, 0x0038, 0x003b, 0x003e, 0x0061, 0x0062, 0x006a, 0x006d, 0x0071, 0x0072,
            0x0076, 0x0084, 0x008d, 0x0092, 0x009f, 0x00a0, 0x00a7, 0x00a8, 0x00af, 0x00c8, 0x00cd,
            0x00ef, 0x00f0, 0x00fe,
        ] {
            assert!(selector(Direction::ServerToClient, value).is_some());
        }
    }
}
