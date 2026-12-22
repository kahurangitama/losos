//! What the SIM card probe found, for the Tests page (docs/GSM.md). Nothing here identifies the card fully: only the operator part of the IMSI and
//! the last digits of the serial number are kept.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SimState {
    /// The board has no SIM driver.
    #[default]
    Unsupported,
    /// Nothing answered the reset at any voltage: no card, or the interface does not work.
    NoAnswer,
    /// Something answered, but not with a valid answer to reset.
    BadAnswer,
    /// The card answered the reset, then a command failed; see `SimProbe::sw`.
    Failed,
    /// Works, but wants its PIN before it shows more than the serial number.
    PinNeeded,
    /// The typed PIN was wrong.
    PinWrong,
    /// The PIN is blocked.
    Blocked,
    Ready,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SimProbe {
    pub state: SimState,
    /// Card supply in mV at which it answered.
    pub mv: u16,
    /// Low bits of the controller's line settings in use (convention, parity).
    pub line: u8,
    pub atr: [u8; 33],
    pub atr_len: u8,
    /// PIN tries left.
    pub tries: u8,
    /// Last digits of the card's serial number.
    pub iccid_tail: [u8; 4],
    /// First five digits of the IMSI: country and network.
    pub network: [u8; 5],
    /// Operator name on the card, UTF-8.
    pub name: [u8; 48],
    pub name_len: u8,
    /// Room for messages on the card.
    pub sms_slots: u8,
    pub has_centre: bool,
    /// Status word of the command that failed, 0 if the card fell silent.
    pub sw: u16,
    /// Controller registers after the last try: interrupt status, CTL0, CTL1, FIFO counts.
    pub regs: [u32; 4],
}

impl Default for SimProbe {
    fn default() -> Self {
        SimProbe {
            state: SimState::Unsupported,
            mv: 0,
            line: 0,
            atr: [0; 33],
            atr_len: 0,
            tries: 0,
            iccid_tail: [b'-'; 4],
            network: [b'-'; 5],
            name: [0; 48],
            name_len: 0,
            sms_slots: 0,
            has_centre: false,
            sw: 0,
            regs: [0; 4],
        }
    }
}

impl SimProbe {
    pub fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..self.name_len as usize]).unwrap_or("")
    }
}
