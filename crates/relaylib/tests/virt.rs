//! Adaptador virtual: paquetes PC->teléfono inyectados y paquetes
//! teléfono->PC (destino 10.0.0.3) desviados al canal de salida.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::Duration;

fn ipv4_packet(proto: u8, src: [u8; 4], dst: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; 20];
    p[0] = 0x45;
    let total = (20 + payload.len()) as u16;
    p[2..4].copy_from_slice(&total.to_be_bytes());
    p[8] = 64;
    p[9] = proto;
    p[12..16].copy_from_slice(&src);
    p[16..20].copy_from_slice(&dst);
    p.extend_from_slice(payload);
    p
}

#[test]
fn virt_bidirectional_packet_flow() {
    let (inject_tx, inject_rx) = mpsc::channel::<Vec<u8>>();
    let (egress_tx, egress_rx) = mpsc::channel::<Vec<u8>>();
    let port = 31999u16;
    std::thread::spawn(move || {
        let _ = relaylib::relay_with_virt(port, inject_rx, egress_tx);
    });
    std::thread::sleep(Duration::from_millis(300));

    // Cliente "teléfono": se conecta y consume el id de 4 bytes.
    let mut phone = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    phone.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut id = [0u8; 4];
    phone.read_exact(&mut id).expect("client id");

    // Teléfono -> PC (ICMP echo hacia 10.0.0.3): debe salir por egress.
    let to_pc = ipv4_packet(1, [10, 0, 0, 2], [10, 0, 0, 3], &[8, 0, 0, 0, 0, 1, 0, 1]);
    phone.write_all(&to_pc).unwrap();
    let got = egress_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("packet to PC virt channel");
    assert_eq!(got, to_pc);

    // PC -> teléfono (TCP hacia 10.0.0.2): debe llegar crudo al cliente.
    let to_phone = ipv4_packet(6, [10, 0, 0, 3], [10, 0, 0, 2], &[0u8; 20]);
    inject_tx.send(to_phone.clone()).unwrap();
    let mut buf = vec![0u8; to_phone.len()];
    phone.read_exact(&mut buf).expect("injected packet");
    assert_eq!(buf, to_phone);
}
