//! How much each process sends and receives: the kernel counts the bytes of every TCP
//! connection (`tcp_info`, asked of `NETLINK_SOCK_DIAG`), and a process's sockets are the
//! `socket:[INODE]` links of its open files (readable for the user's own processes). UDP
//! is not counted: the kernel keeps no such numbers for it.

use std::{collections::HashMap, path::Path};

const NETLINK_SOCK_DIAG: i32 = 4;
const SOCK_DIAG_BY_FAMILY: u16 = 20;
const NLM_F_REQUEST: u16 = 1;
const NLM_F_DUMP: u16 = 0x300;
const NLMSG_DONE: u16 = 3;
const NLMSG_ERROR: u16 = 2;
const INET_DIAG_INFO: u16 = 2;
/// Where the sent bytes the other side acknowledged, and the received bytes, stand in
/// `struct tcp_info` (Linux 4.2 and later).
const BYTES_ACKED: usize = 120;
const BYTES_RECEIVED: usize = 128;

/// The bytes sent and received so far by every TCP socket, by its inode.
pub fn bytes_by_inode() -> HashMap<u64, u64> {
    let mut bytes = HashMap::new();
    for family in [libc::AF_INET as u8, libc::AF_INET6 as u8] {
        let _ = dump(family, &mut bytes);
    }
    bytes
}

fn dump(family: u8, bytes: &mut HashMap<u64, u64>) -> std::io::Result<()> {
    // SAFETY: a new netlink socket owned by this function and closed at its end.
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            NETLINK_SOCK_DIAG,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    struct Closing(i32);
    impl Drop for Closing {
        fn drop(&mut self) {
            // SAFETY: the descriptor this guard owns.
            unsafe { libc::close(self.0) };
        }
    }
    let _closing = Closing(fd);
    // nlmsghdr (16) + inet_diag_req_v2 (56).
    let mut request = vec![0u8; 72];
    request[0..4].copy_from_slice(&72u32.to_ne_bytes());
    request[4..6].copy_from_slice(&SOCK_DIAG_BY_FAMILY.to_ne_bytes());
    request[6..8].copy_from_slice(&(NLM_F_REQUEST | NLM_F_DUMP).to_ne_bytes());
    request[8..12].copy_from_slice(&1u32.to_ne_bytes());
    request[16] = family;
    request[17] = libc::IPPROTO_TCP as u8;
    request[18] = 1 << (INET_DIAG_INFO - 1);
    request[20..24].copy_from_slice(&u32::MAX.to_ne_bytes());
    // SAFETY: sending a buffer this function owns.
    let sent = unsafe { libc::send(fd, request.as_ptr().cast(), request.len(), 0) };
    if sent < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut buffer = vec![0u8; 65536];
    loop {
        // SAFETY: receiving into a buffer this function owns.
        let read = unsafe { libc::recv(fd, buffer.as_mut_ptr().cast(), buffer.len(), 0) };
        if read <= 0 {
            return Ok(());
        }
        if parse(&buffer[..read as usize], bytes) {
            return Ok(());
        }
    }
}

/// Reads netlink messages of socket diagnostics; true at the end of the dump.
pub fn parse(mut data: &[u8], bytes: &mut HashMap<u64, u64>) -> bool {
    let u32_at = |data: &[u8], at: usize| {
        data.get(at..at + 4)
            .map(|slice| u32::from_ne_bytes(slice.try_into().unwrap()))
    };
    let u16_at = |data: &[u8], at: usize| {
        data.get(at..at + 2)
            .map(|slice| u16::from_ne_bytes(slice.try_into().unwrap()))
    };
    let u64_at = |data: &[u8], at: usize| {
        data.get(at..at + 8)
            .map(|slice| u64::from_ne_bytes(slice.try_into().unwrap()))
    };
    while data.len() >= 16 {
        let length = u32_at(data, 0).unwrap_or(0) as usize;
        let kind = u16_at(data, 4).unwrap_or(0);
        if length < 16 || length > data.len() {
            return true;
        }
        if kind == NLMSG_DONE || kind == NLMSG_ERROR {
            return true;
        }
        let message = &data[16..length];
        // inet_diag_msg: 72 bytes, the inode at 68; then attributes.
        if message.len() >= 72 {
            let inode = u32_at(message, 68).unwrap_or(0) as u64;
            let mut attributes = &message[72..];
            while attributes.len() >= 4 {
                let attribute_length = u16_at(attributes, 0).unwrap_or(0) as usize;
                let attribute_kind = u16_at(attributes, 2).unwrap_or(0);
                if attribute_length < 4 || attribute_length > attributes.len() {
                    break;
                }
                if attribute_kind == INET_DIAG_INFO {
                    let info = &attributes[4..attribute_length];
                    if let (Some(acked), Some(received)) =
                        (u64_at(info, BYTES_ACKED), u64_at(info, BYTES_RECEIVED))
                    {
                        bytes.insert(inode, acked.saturating_add(received));
                    }
                }
                let step = (attribute_length + 3) & !3;
                attributes = &attributes[step.min(attributes.len())..];
            }
        }
        let step = (length + 3) & !3;
        data = &data[step.min(data.len())..];
    }
    false
}

/// The bytes of a process's TCP sockets: the inodes of its open files that are sockets.
pub fn bytes_of(folder: &Path, bytes: &HashMap<u64, u64>) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder.join("fd")) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| std::fs::read_link(entry.path()).ok())
        .filter_map(|target| {
            let text = target.to_string_lossy().into_owned();
            text.strip_prefix("socket:[")?
                .strip_suffix(']')?
                .parse::<u64>()
                .ok()
        })
        .filter_map(|inode| bytes.get(&inode))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_messages_give_each_sockets_bytes() {
        let mut message = vec![0u8; 16 + 72 + 4 + 136];
        let length = message.len() as u32;
        message[0..4].copy_from_slice(&length.to_ne_bytes());
        message[4..6].copy_from_slice(&SOCK_DIAG_BY_FAMILY.to_ne_bytes());
        message[16 + 68..16 + 72].copy_from_slice(&4242u32.to_ne_bytes());
        let attribute = 16 + 72;
        message[attribute..attribute + 2].copy_from_slice(&(4u16 + 136).to_ne_bytes());
        message[attribute + 2..attribute + 4].copy_from_slice(&INET_DIAG_INFO.to_ne_bytes());
        message[attribute + 4 + BYTES_ACKED..attribute + 4 + BYTES_ACKED + 8]
            .copy_from_slice(&1000u64.to_ne_bytes());
        message[attribute + 4 + BYTES_RECEIVED..attribute + 4 + BYTES_RECEIVED + 8]
            .copy_from_slice(&500u64.to_ne_bytes());
        let mut done = vec![0u8; 16];
        done[0..4].copy_from_slice(&16u32.to_ne_bytes());
        done[4..6].copy_from_slice(&NLMSG_DONE.to_ne_bytes());
        message.extend(done);
        let mut bytes = HashMap::new();
        assert!(parse(&message, &mut bytes));
        assert_eq!(bytes.get(&4242), Some(&1500));
    }

    #[test]
    fn this_processs_own_connection_is_counted() {
        // A connection to itself over the loopback: its bytes are seen on its sockets.
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        client.write_all(&[7u8; 4000]).unwrap();
        let mut read = vec![0u8; 4000];
        server.read_exact(&mut read).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let bytes = bytes_by_inode();
        let mine = bytes_of(Path::new("/proc/self"), &bytes);
        assert!(mine >= 8000, "{mine}");
    }
}
