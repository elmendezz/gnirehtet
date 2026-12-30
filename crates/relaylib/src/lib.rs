/*
 * Copyright (C) 2017 Genymobile
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

mod relay;
pub use crate::relay::byte_buffer;

use crate::relay::Relay;
use std::io;

pub fn relay(port: u16) -> io::Result<()> {
    Relay::new(port).run()
}

/// The PC's IP on the virtual adapter (the phone is 10.0.0.2, see android).
pub const VIRT_PC_IP: u32 = 0x0A00_0003;
pub const VIRT_PHONE_IP: u32 = 0x0A00_0002;

/// Relay with a bidirectional virtual adapter:
/// - `inject_rx`: raw IP packets read from the PC (tun) toward the phone.
/// - `egress_tx`: raw IP packets from the phone destined to the PC's virtual IP.
pub fn relay_with_virt(
    port: u16,
    inject_rx: std::sync::mpsc::Receiver<Vec<u8>>,
    egress_tx: std::sync::mpsc::Sender<Vec<u8>>,
) -> io::Result<()> {
    Relay::new(port).with_virt(inject_rx, egress_tx).run()
}
